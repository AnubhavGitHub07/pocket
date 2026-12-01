use std::path::Path;

fn main() {
    embuild::espidf::sysenv::output();

    // Both are compiled into the firmware; fail early with a hint if missing.
    for (file, hint) in [
        (
            "cfg.toml",
            "copy cfg.example.toml to cfg.toml and fill in your Wi-Fi",
        ),
        (
            "index.obax",
            "run `mise run index` to build it from the repo's pocket.toml",
        ),
    ] {
        println!("cargo:rerun-if-changed={file}");
        if !Path::new(file).exists() {
            panic!("{file} is missing: {hint}");
        }
    }
}
