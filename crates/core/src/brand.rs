//! Everything that changes when the program gets its final name.

/// The name people see.
pub const NAME: &str = "Motter Player";
/// The line below the name.
pub const BY: &str = "by Motter Company";
/// The folder with the settings, below the system's folder for them.
pub const DATA_DIR: &str = "motter-player";
/// Start of the names of published files.
pub const FILE_NAME: &str = "Motter-Player";
/// `owner/project` on GitHub. The updater is off as long as there is none.
pub const PROJECT: Option<&str> = Some("r1pperI/motter-player");
/// The application of the project's owner in the Discord Developer Portal.
pub const DISCORD_CLIENT_ID: Option<&str> = None;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
