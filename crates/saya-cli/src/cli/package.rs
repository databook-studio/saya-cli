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
    /// Show one installed package: where it came from, its pin and digest,
    /// trust, and the commands and skills it provides. Offline; it reads the
    /// lock and re-verifies the stored files.
    Show {
        /// The package's name, as `saya package list` shows it.
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Re-check every installed package against its recorded digest.
    Verify,
    /// Re-fetch the ref a package was added from and, when it points at a new
    /// commit, show what changes and re-pin on your yes. Never automatic.
    Update {
        /// The package to update; omit it to check every package in the scope.
        #[arg(value_name = "NAME")]
        name: Option<String>,
        /// Update this project's packages instead of yours.
        #[arg(long)]
        project: bool,
        /// Re-pin without asking; the changes are still shown first.
        #[arg(long, short = 'y')]
        yes: bool,
    },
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
