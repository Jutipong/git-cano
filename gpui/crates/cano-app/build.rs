fn main() {
    // The .rc embeds the exe icon and manifest; a failed compile must stop the build rather than ship an exe without them.
    #[cfg(windows)]
    embed_resource::compile("git-cano.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    println!("cargo:rerun-if-env-changed=CANO_UPDATER_PUBKEY");
}
