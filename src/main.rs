use clap::Parser;

fn main() -> anyhow::Result<()> {
    let cli = app::Cli::parse();
    app::run(&cli)
}
