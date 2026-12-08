use clap::Parser;

fn main() -> anyhow::Result<()> {
    let cli = skimd::Cli::parse();
    skimd::run(&cli)
}
