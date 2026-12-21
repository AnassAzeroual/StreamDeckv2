// Build script: fail loudly when the compiled Windows resource cannot embed.
#![allow(clippy::expect_used)]

fn main() {
    println!("cargo:rerun-if-changed=assets/server.rc");
    println!("cargo:rerun-if-changed=assets/server-icon.ico");

    // Embed the server icon (StreamDeck + database badge) into the Windows
    // executable so shortcuts, the taskbar and Installed apps pick it up.
    #[cfg(windows)]
    embed_resource::compile("assets/server.rc", embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed the StreamDeck Server icon");
}
