//! The capture's spool of tool calls: a private file with no name, made in
//! the temporary directory and unlinked at once, read back from its start
//! when the turn is filed.

use std::fs::File;
use std::io::{self, BufWriter, Seek};

use serde_json::Value;

/// A private file with no name.
pub fn unnamed() -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!(
        "neosian-capture-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

/// The spool flushed and read from its start, or why it cannot be.
pub fn rewound(spool: Option<BufWriter<File>>) -> Result<Option<File>, String> {
    match spool.map(BufWriter::into_inner) {
        Some(Ok(mut file)) => file
            .rewind()
            .map(|()| Some(file))
            .map_err(|e| e.to_string()),
        Some(Err(error)) => Err(error.error().to_string()),
        None => Ok(None),
    }
}

/// What one held call takes: its id, its name and its input as JSON text.
pub fn size(id: &str, name: &str, input: &Value) -> u64 {
    (id.len() + name.len() + input.to_string().len()) as u64
}
