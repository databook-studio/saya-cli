// Installed packages as the third source of commands. They load after the
// user's and the project's files, so a package command can never displace one
// the user or the repository wrote; a collision is a diagnostic naming both.

/// Loads the user's, the project's and then each package's commands.
pub(crate) fn load_with(
    user_dir: &Path,
    project_dir: Option<&Path>,
    packages: &PackageSet,
) -> UserCommands {
    let mut commands = UserCommands::default();
    commands.load_dir(CommandSource::User, user_dir);
    if let Some(dir) = project_dir {
        commands.load_dir(CommandSource::Project, dir);
    }
    for note in &packages.notices {
        commands.notice(note.clone());
    }
    for package in &packages.provided {
        let first_note = commands.notices.len();
        commands.load_dir(CommandSource::Package, &package.commands_dir);
        for entry in commands.entries.values_mut() {
            if let Entry::Ready(command) = entry
                && command.source == CommandSource::Package
                && command.origin.is_none()
            {
                command.origin = Some(package.origin.clone());
            }
        }
        for note in &mut commands.notices[first_note..] {
            *note = format!("package {}: {note}", package.origin);
        }
    }
    commands
}
