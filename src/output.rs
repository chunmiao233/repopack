use crate::cli::Cli;
use crate::error::{Error, Result};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub fn deliver(cli: &Cli, document: &[u8]) -> Result<()> {
    if cli.output.as_path() == Path::new("-") {
        write_stdout(document)
    } else {
        write_new_file(&cli.output, document)
    }
}

pub fn write_stdout(bytes: &[u8]) -> Result<()> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    write_and_flush(&mut handle, bytes)
        .map_err(|error| Error::runtime(format!("write failed for stdout: {error}")))
}

pub fn emit_report(bytes: &[u8]) -> Result<()> {
    let stderr = io::stderr();
    let mut handle = stderr.lock();
    write_and_flush(&mut handle, bytes)
        .map_err(|error| Error::runtime(format!("write failed for stderr: {error}")))
}

fn write_new_file(path: &Path, document: &[u8]) -> Result<()> {
    let mut file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => file,
        Err(error) => return Err(map_create_error(path, error)),
    };

    let write_result = write_and_flush(&mut file, document);
    drop(file);

    match write_result {
        Ok(()) => Ok(()),
        Err(error) => {
            let reason = remove_incomplete(path, &error);
            Err(Error::runtime(format!(
                "write failed for {}: {reason}",
                path.display()
            )))
        }
    }
}

fn write_and_flush<W: Write>(writer: &mut W, bytes: &[u8]) -> io::Result<()> {
    writer.write_all(bytes)?;
    loop {
        match writer.flush() {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn map_create_error(path: &Path, error: io::Error) -> Error {
    if error.kind() == io::ErrorKind::AlreadyExists || fs::symlink_metadata(path).is_ok() {
        Error::runtime(format!("output already exists: {}", path.display()))
    } else {
        Error::runtime(format!(
            "write failed for {}: {error}",
            path.display()
        ))
    }
}

fn remove_incomplete(path: &Path, error: &io::Error) -> String {
    match fs::remove_file(path) {
        Ok(()) => error.to_string(),
        Err(cleanup) if cleanup.kind() == io::ErrorKind::NotFound => error.to_string(),
        Err(cleanup) => format!("{error}; also failed to remove incomplete output: {cleanup}"),
    }
}
