//! Release signing tool for the GPUI in-app updater (minisign, Ed25519).
//! Not shipped in the app — packaging only.
//!
//!   cargo run --release --example sign_update -- gen <dir>
//!       Generate a keypair in <dir>/minisign.key + minisign.pub and print
//!       the public key. Password from CANO_SIGN_PASSWORD (required).
//!   cargo run --release --example sign_update -- sign <keyfile> <file> <out.sig>
//!       Sign <file> into <out.sig>. Password from CANO_SIGN_PASSWORD.

use std::io::Cursor;
use std::path::Path;

use minisign::{KeyAlgorithm, KeyPair, SecretKeyBox};

fn password() -> String {
    std::env::var("CANO_SIGN_PASSWORD").expect("CANO_SIGN_PASSWORD env var is required")
}

fn generate(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let KeyPair { pk, sk } =
        KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, Some(password()))
            .map_err(|e| e.to_string())?;
    let sk_str = sk.to_box(None).map_err(|e| e.to_string())?.to_string();
    let pk_str = pk.to_box().map_err(|e| e.to_string())?.to_string();
    std::fs::write(dir.join("minisign.key"), &sk_str).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("minisign.pub"), &pk_str).map_err(|e| e.to_string())?;
    println!("{pk_str}");
    Ok(())
}

fn sign(keyfile: &Path, file: &Path, out: &Path) -> Result<(), String> {
    let sk_str = std::fs::read_to_string(keyfile).map_err(|e| e.to_string())?;
    let sk_box = SecretKeyBox::from_string(&sk_str).map_err(|e| e.to_string())?;
    let sk = sk_box
        .into_secret_key(Some(password()))
        .map_err(|e| e.to_string())?;
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    let signature_box =
        minisign::sign(None, &sk, Cursor::new(data), None, None).map_err(|e| e.to_string())?;
    std::fs::write(out, signature_box.into_string()).map_err(|e| e.to_string())?;
    Ok(())
}

fn verify(pubfile: &Path, file: &Path, sigfile: &Path) -> Result<(), String> {
    let pub_text = std::fs::read_to_string(pubfile).map_err(|e| e.to_string())?;
    let key_line = pub_text
        .lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with("untrusted comment"))
        .ok_or("no key line in public key file")?;
    let public_key =
        minisign_verify::PublicKey::from_base64(key_line.trim()).map_err(|e| e.to_string())?;
    let sig_text = std::fs::read_to_string(sigfile).map_err(|e| e.to_string())?;
    let signature =
        minisign_verify::Signature::decode(&sig_text).map_err(|e| e.to_string())?;
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    public_key
        .verify(&data, &signature, false)
        .map_err(|e| e.to_string())?;
    println!("OK {file}", file = file.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("gen") if args.len() == 2 => generate(Path::new(&args[1])),
        Some("sign") if args.len() == 4 => {
            sign(Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3]))
        }
        Some("verify") if args.len() == 4 => {
            verify(Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3]))
        }
        _ => {
            eprintln!("usage: sign_update gen <dir> | sign <keyfile> <file> <out.sig> | verify <pubfile> <file> <sigfile>");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("sign_update: {e}");
        std::process::exit(1);
    }
}
