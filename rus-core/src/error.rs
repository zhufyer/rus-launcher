//! One error type for the whole core. Its `Display` is written for players:
//! it is what a toast or the play bar shows.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The network could not be reached, or the request timed out.
    Offline(String),
    /// A service answered with an error status.
    Http { url: String, status: u16 },
    /// A file on disk could not be read or written.
    Io(String),
    /// A download did not match the checksum it was published with.
    Checksum { file: String, expected: String, got: String },
    /// A signature did not verify (Horizon releases).
    Signature(String),
    /// Data from a service or a file could not be understood.
    Parse(String),
    /// No Java runtime fits this version.
    JavaMissing { major: u32 },
    /// The user stopped the work.
    Cancelled,
    /// An account sign-in that has to be done again (expired, revoked).
    Auth(String),
    /// Anything else, already phrased for the player.
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Offline(what) => write!(f, "Could not reach the network ({what})."),
            Error::Http { url, status } => {
                let host = url.split("//").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or(url);
                write!(f, "{host} answered with {status}.")
            }
            Error::Io(what) => write!(f, "{what}"),
            Error::Checksum { file, .. } => {
                write!(f, "{file} did not match its checksum, so it was not used.")
            }
            Error::Signature(what) => write!(f, "{what}"),
            Error::Parse(what) => write!(f, "{what}"),
            Error::JavaMissing { major } => write!(f, "Java {major} is missing."),
            Error::Cancelled => write!(f, "Cancelled."),
            Error::Auth(what) => write!(f, "{what}"),
            Error::Other(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(format!("Disk error: {error}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error::Parse(format!("Could not read the data ({error})."))
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        Error::Io(format!("Could not open the archive ({error})."))
    }
}

/// Adds the path to an I/O error so the message says which file.
pub trait IoContext<T> {
    fn at(self, path: &std::path::Path) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: &std::path::Path) -> Result<T> {
        self.map_err(|error| Error::Io(format!("{}: {error}", path.display())))
    }
}
