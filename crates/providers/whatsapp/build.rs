use std::{env, path::PathBuf, process::Command};

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"));
    let archive = out.join("libwhatsapp_bridge.a");

    let status = Command::new("go")
        .current_dir("go")
        .env("CGO_ENABLED", "1")
        .args(["build", "-buildmode=c-archive", "-o"])
        .arg(&archive)
        .arg(".")
        .status()
        .expect("failed to execute go build");

    assert!(status.success(), "go build failed");

    // See src/musl_start.rs, which runs what is moved here.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("musl") {
        let status = Command::new("objcopy")
            .arg("--rename-section")
            // Without section flags: given any, older binutils drop the
            // section's relocations, and with them the function's address.
            .arg(".init_array=go_init_array")
            .arg(&archive)
            .status()
            .expect("failed to execute objcopy");
        assert!(status.success(), "objcopy failed");
    }

    println!("cargo:rerun-if-changed=go/go.mod");
    println!("cargo:rerun-if-changed=go/go.sum");
    println!("cargo:rerun-if-changed=go/bridge.go");
    println!("cargo:rerun-if-changed=go/main.go");
    println!("cargo:rerun-if-changed=go/lib.go");
    println!("cargo:rerun-if-changed=go/passkey.go");
    println!("cargo:rerun-if-changed=go/cable_qr.go");
    println!("cargo:rerun-if-changed=go/cable_const.go");
    println!("cargo:rerun-if-changed=go/cable_config.go");
    println!("cargo:rerun-if-changed=go/cable_eid.go");
    println!("cargo:rerun-if-changed=go/cable_tunnel.go");
    println!("cargo:rerun-if-changed=go/cable_noise.go");
    println!("cargo:rerun-if-changed=go/cable_ctap.go");
    println!("cargo:rerun-if-changed=go/cable_session.go");
    println!("cargo:rerun-if-changed=go/cable_ble_linux.go");
    println!("cargo:rerun-if-changed=go/cable_ble_other.go");
    println!("cargo:rerun-if-changed=go/connection_recovery.go");
    println!("cargo:rerun-if-changed=go/group_names.go");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=whatsapp_bridge");

    #[cfg(target_os = "linux")]
    {
        println!("cargo:rustc-link-lib=pthread");
        println!("cargo:rustc-link-lib=dl");
    }

    #[cfg(target_os = "macos")]
    {
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=Security");
        // The Go runtime's cgo-based resolver (used transitively by the
        // caBLE tunnel's networking code) references res_9_* symbols that
        // live in libresolv, not libSystem. Without this the release build
        // fails to link with "symbol(s) not found for architecture arm64".
        println!("cargo:rustc-link-lib=resolv");
    }

    // System libraries required by the Go runtime when linking a cgo
    // c-archive on Windows (GNU toolchain).
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rustc-link-lib=ws2_32");
        println!("cargo:rustc-link-lib=winmm");
        println!("cargo:rustc-link-lib=ntdll");
        println!("cargo:rustc-link-lib=userenv");
    }
}
