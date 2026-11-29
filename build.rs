use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    let notices = "assets/licenses.txt";
    println!("cargo:rerun-if-changed={notices}");

    let content = match fs::read(notices) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(err),
    };
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("licenses.txt"),
        content,
    )
}
