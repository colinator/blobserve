//! Informational commands do not initialize config, storage or a listener.
use std::{ffi::OsString, io, path::Path};

pub const SKILL: &str = include_str!("../skills/blobserve/SKILL.md");
const UPLOAD: &str = include_str!("../skills/blobserve/scripts/upload.py");
const DOWNLOAD: &str = include_str!("../skills/blobserve/scripts/download.py");
const HELP: &str = "Blobserve — authenticated binary artifact storage

Usage:
  blobserve [--headless] [--listen-all | --lan]
  blobserve --version
  blobserve skill show
  blobserve skill export DIRECTORY

The skill and Python helpers are embedded in this executable. Export creates a
new directory and refuses to overwrite an existing one. Python 3.9+ runs helpers.
Server configuration uses BLOBSERVE_* environment variables; see the agent guide.
";

pub fn handle(args: &[OsString]) -> io::Result<bool> {
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("blobserve {}", env!("CARGO_PKG_VERSION"));
        return Ok(true);
    }
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        print!("{HELP}");
        return Ok(true);
    }
    if args.len() == 2 && args[0] == "skill" && args[1] == "show" {
        print!("{SKILL}");
        return Ok(true);
    }
    if args.len() == 3 && args[0] == "skill" && args[1] == "export" {
        export(Path::new(&args[2]))?;
        println!("Exported skill to {}", Path::new(&args[2]).display());
        return Ok(true);
    }
    if args
        .iter()
        .all(|a| a == "--headless" || a == "--listen-all" || a == "--lan")
    {
        return Ok(false);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "Invalid arguments; run blobserve --help",
    ))
}

fn export(directory: &Path) -> io::Result<()> {
    if let Some(parent) = directory.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    // Creating the directory exclusively prevents accidental overwrites of installed skills.
    std::fs::create_dir(directory)?;
    std::fs::create_dir(directory.join("scripts"))?;
    for (name, content) in [
        ("SKILL.md", SKILL),
        ("scripts/upload.py", UPLOAD),
        ("scripts/download.py", DOWNLOAD),
    ] {
        use io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))?
            .write_all(content.as_bytes())?;
    }
    Ok(())
}
