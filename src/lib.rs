//! サンプルの CLI。名前を受け取って、あいさつを表示する。

use clap::Parser;

/// サンプルの CLI。名前を受け取って、あいさつを表示する
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// あいさつする相手
    #[arg(default_value = "world")]
    pub name: String,
}

/// CLI の本体。あいさつを標準出力に書く。
///
/// # Errors
///
/// 名前が空(空白だけを含む)のときにエラーを返す。
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    println!("{}", greet(&cli.name)?);
    Ok(())
}

/// あいさつ文を作る。
///
/// # Errors
///
/// 名前が空(空白だけを含む)のときにエラーを返す。
pub fn greet(name: &str) -> anyhow::Result<String> {
    let name = name.trim();
    anyhow::ensure!(!name.is_empty(), "名前が空です");
    Ok(format!("Hello, {name}!"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn greet_trims_name() {
        assert_eq!(greet("  Rust ").unwrap(), "Hello, Rust!");
    }

    #[test]
    fn greet_rejects_blank_name() {
        assert_eq!(greet("  ").unwrap_err().to_string(), "名前が空です");
    }
}
