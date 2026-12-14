fn main() {
    #[cfg(windows)]
    embed_resource::compile("git-cano.rc", embed_resource::NONE);
    println!("cargo:rerun-if-env-changed=CANO_UPDATER_PUBKEY");
}
