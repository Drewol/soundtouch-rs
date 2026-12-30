//Partially borrowed from sdl2-sys

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

const SOUNDTOUCH_URL: &str = "https://www.surina.net/soundtouch/soundtouch-2.4.1.tar.gz";
const SOUNDTOUCH_SHA256: &str = "e07abf20ce8f95850c280132e1f61ad400fc1f4011b7fac698a503de6aab6733";

fn compile_soundtouch(src: impl AsRef<Path>) -> PathBuf {
    let mut cfg = cmake::Config::new(src);
    cfg.profile("release");
    cfg.define("SOUNDSTRETCH", "OFF");

    cfg.build()
}

/// Downloads, verifies and unpacks the soundtouch sources into `out_dir`,
/// returning the path to the source tree.
fn fetch_soundtouch(out_dir: &Path) -> PathBuf {
    let src = out_dir.join("soundtouch-src");
    // Written last and named after the checksum, so that interrupted unpacks and
    // version changes both result in a fresh download.
    let marker = src.join(format!(".unpacked-{SOUNDTOUCH_SHA256}"));
    let root = src.join("soundtouch");
    if marker.exists() {
        return root;
    }

    let archive = ureq::get(SOUNDTOUCH_URL)
        .call()
        .and_then(|mut response| response.body_mut().read_to_vec())
        .unwrap_or_else(|e| panic!("Failed to download {SOUNDTOUCH_URL}: {e}"));

    let checksum = format!("{:x}", Sha256::digest(&archive));
    assert_eq!(
        checksum, SOUNDTOUCH_SHA256,
        "Checksum mismatch for {SOUNDTOUCH_URL}"
    );

    if src.exists() {
        fs::remove_dir_all(&src).expect("Failed to remove old soundtouch sources");
    }
    fs::create_dir_all(&src).expect("Failed to create soundtouch source directory");

    let mut archive = tar::Archive::new(GzDecoder::new(archive.as_slice()));
    for entry in archive.entries().expect("Failed to read soundtouch archive") {
        let mut entry = entry.expect("Failed to read soundtouch archive");
        // The archive has a symlink that isn't needed for the build, and creating
        // symlinks requires extra privileges on Windows.
        if entry.header().entry_type().is_symlink() {
            continue;
        }
        entry
            .unpack_in(&src)
            .expect("Failed to unpack soundtouch archive");
    }

    fs::write(&marker, "").expect("Failed to write soundtouch marker file");
    root
}

fn main() {
    let out_path =
        PathBuf::from(env::var("OUT_DIR").expect("environment variable `OUT_DIR' exists"));
    let src = fetch_soundtouch(&out_path);
    let compiled_path = compile_soundtouch(&src);

    println!(
        "cargo:rustc-link-search={}",
        compiled_path.join("lib64").display()
    );
    println!(
        "cargo:rustc-link-search={}",
        compiled_path.join("lib").display()
    );

    let includes = src.join("include").to_str().unwrap().to_string();
    println!("cargo:include={}", includes);

    let bindings = bindgen::builder()
        .header("wrapper.hpp")
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .enable_cxx_namespaces()
        .respect_cxx_access_specs(true)
        .allowlist_type("soundtouch::SoundTouch")
        .clang_arg(format!("-I{}", includes))
        .generate()
        .expect("Failed");


    println!("cargo:rustc-link-lib=static=SoundTouch");
    
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    if target_os == "macos" {
        println!("cargo:rustc-link-lib=c++");
    }
    else if target_os != "windows" {
        println!("cargo:rustc-link-lib=stdc++");
    } 

    bindings
        .write_to_file(out_path.join("bindings.rs"))
        .expect("Failed writing bindings.rs")
}
