//! Release signing for the updater (dev only, never shipped).
//!   doki-sign keygen <private key file> <public key file>   new keypair; refuses to overwrite a key
//!   doki-sign sign <private key file> <setup.exe> <version> prints the base64 signature (version, name, sha256)
//! The private key file holds the base64 32-byte ed25519 seed. It is never printed.

use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use app_lib::updater;

fn read_key(path: &str) -> Result<SigningKey, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let seed: [u8; 32] = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .ok()
        .and_then(|s| s.try_into().ok())
        .ok_or("the private key file is invalid")?;
    Ok(SigningKey::from_bytes(&seed))
}

fn run(args: &[String]) -> Result<(), String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    match args {
        [cmd, key, public] if cmd == "keygen" => {
            if std::path::Path::new(key).exists() {
                return Err(format!("{key} already exists: not overwriting a signing key"));
            }
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
            if let Some(dir) = std::path::Path::new(key).parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(key, b64.encode(seed)).map_err(|e| format!("{key}: {e}"))?;
            let pk = b64.encode(SigningKey::from_bytes(&seed).verifying_key().to_bytes());
            std::fs::write(public, &pk).map_err(|e| format!("{public}: {e}"))?;
            println!("public key written to {public}");
            Ok(())
        }
        [cmd, key, file, version] if cmd == "sign" => {
            let key = read_key(key)?;
            let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
            let setup = std::path::Path::new(file).file_name().ok_or("no file name")?.to_string_lossy().into_owned();
            let sha256 = format!("{:x}", Sha256::digest(&bytes));
            let signature = b64.encode(key.sign(&updater::signed_message(version, &setup, &sha256)).to_bytes());
            let latest = updater::LatestJson { version: version.clone(), notes: String::new(), setup, sha256, signature };
            // The key must match the one compiled into the app, or every update would be refused.
            updater::verify(&bytes, &latest, updater::PUBKEY)
                .map_err(|e| format!("signature does not verify with app/src-tauri/update_pubkey.txt: {e}"))?;
            println!("{}", latest.signature);
            Ok(())
        }
        _ => Err("usage: doki-sign keygen <key> <pubkey-out> | doki-sign sign <key> <setup.exe> <version>".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("doki-sign: {e}");
        std::process::exit(1);
    }
}
