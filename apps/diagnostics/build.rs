//! Records what a benchmark report must say about the build: the toolchain
//! channel of the repository and the commit given in `WORDLEDGER_GIT_SHA`.

use std::{env, fs};

const TOOLCHAIN_FILE: &str = "../../rust-toolchain.toml";
const UNKNOWN: &str = "unknown";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={TOOLCHAIN_FILE}");
    println!("cargo::rerun-if-env-changed=WORDLEDGER_GIT_SHA");

    let toolchain = fs::read_to_string(TOOLCHAIN_FILE).ok();
    let channel = toolchain.as_deref().and_then(channel).unwrap_or(UNKNOWN);
    println!("cargo::rustc-env=WORDLEDGER_BUILD_TOOLCHAIN={channel}");

    let git_sha = env::var("WORDLEDGER_GIT_SHA").ok();
    let git_sha = git_sha.as_deref().filter(|sha| is_one_word(sha));
    let git_sha = git_sha.unwrap_or(UNKNOWN);
    println!("cargo::rustc-env=WORDLEDGER_BUILD_GIT_SHA={git_sha}");
}

/// The value of the `channel = "..."` line.
fn channel(toolchain: &str) -> Option<&str> {
    let value = toolchain.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("channel")?;
        rest.trim_start().strip_prefix('=')
    })?;
    value.split('"').nth(1).filter(|name| is_one_word(name))
}

/// Safe to place in a `cargo::` line.
fn is_one_word(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_graphic())
}
