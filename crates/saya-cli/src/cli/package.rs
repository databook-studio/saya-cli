use clap::Subcommand;

/// `saya package`: prompt-only packages of slash commands and skills.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum PackageCommand {
    /// Install a package of slash commands and skills from a Git repository
    /// (`https://host/path[@ref]` or `git@host:path[@ref]`), pinned to the
    /// commit it resolves to. A package is text for the model: nothing in it
    /// runs and it grants no permission.
    Add {
        /// The repository, with an optional `@<tag, branch or commit>`.
        #[arg(value_name = "SOURCE")]
        source: String,
        /// Pin it for this project (`.saya/packages.toml`) instead of for you.
        #[arg(long)]
        project: bool,
        /// Install without asking; the package is still shown first.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// List installed packages and whether each still matches its pin.
    List,
    /// Re-check every installed package against its recorded digest.
    Verify,
    /// Remove an installed package.
    Remove {
        /// The package's name, as `saya package list` shows it.
        #[arg(value_name = "NAME")]
        name: String,
        /// Remove it from this project's lock instead of yours.
        #[arg(long)]
        project: bool,
    },
}
