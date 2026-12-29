use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD}, Engine as _};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use x25519_dalek::{PublicKey, StaticSecret};

static SECRETS_FILE_LOCK: Mutex<()> = Mutex::new(());

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    pub nonce: String,
    pub ts: i64,
    pub iv: String,
    pub ciphertext: String,
    pub tag: String,
    pub hmac: String,
}

pub struct EphemeralKeyPair {
    pub secret: StaticSecret,
    pub public_bytes: [u8; 32],
}

pub fn generate_nonce(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(&bytes)
}

pub fn generate_ephemeral_keypair() -> EphemeralKeyPair {
    let secret = StaticSecret::random_from_rng(OsRng);
    let public = PublicKey::from(&secret);
    EphemeralKeyPair {
        secret,
        public_bytes: *public.as_bytes(),
    }
}

pub fn derive_pairing_shared_secret(
    own_secret: &StaticSecret,
    peer_public_bytes: &[u8],
    pin: &str,
) -> Result<[u8; 32], String> {
    if peer_public_bytes.len() != 32 {
        return Err("Kunci publik X25519 harus 32 byte.".into());
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(peer_public_bytes);
    let peer_pub = PublicKey::from(pk);
    let shared = own_secret.diffie_hellman(&peer_pub);

    let salt = format!("awaken-pair-v1:{pin}");
    let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), shared.as_bytes());
    let mut out = [0u8; 32];
    hk.expand(b"awaken-shared-secret", &mut out)
        .map_err(|_| "HKDF pairing gagal.".to_string())?;
    Ok(out)
}

pub fn compute_pair_proof(shared_secret: &[u8; 32], device_id: &str, pin: &str) -> String {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(shared_secret).unwrap();
    mac.update(format!("PAIR_PROOF|{device_id}|{pin}").as_bytes());
    STANDARD.encode(mac.finalize().into_bytes())
}

pub fn verify_pair_proof(
    shared_secret: &[u8; 32],
    device_id: &str,
    pin: &str,
    proof_b64: &str,
) -> bool {
    let expected = compute_pair_proof(shared_secret, device_id, pin);
    constant_time_eq(expected.as_bytes(), proof_b64.as_bytes())
}

fn derive_subkey(master_secret: &[u8; 32], info: &[u8]) -> [u8; 32] {
    let hk = Hkdf::<Sha256>::new(Some(&[]), master_secret);
    let mut out = [0u8; 32];
    hk.expand(info, &mut out).unwrap();
    out
}

pub fn encrypt_and_sign(
    shared_secret: &[u8; 32],
    method: &str,
    path: &str,
    plaintext_utf8: &str,
    ts_sec: i64,
) -> Result<EncryptedEnvelope, String> {
    let nonce = generate_nonce(16);
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);

    let enc_key = derive_subkey(shared_secret, b"awaken-aes-256-gcm-v1");
    let mac_key = derive_subkey(shared_secret, b"awaken-hmac-sha256-v1");

    let cipher = Aes256Gcm::new_from_slice(&enc_key).map_err(|e| e.to_string())?;
    let mut combined = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext_utf8.as_bytes())
        .map_err(|_| "Enkripsi AES-256-GCM gagal.".to_string())?;

    if combined.len() < 16 {
        return Err("Ciphertext invalid.".into());
    }
    let tag = combined.split_off(combined.len() - 16);

    let iv_b64 = STANDARD.encode(iv);
    let cipher_b64 = STANDARD.encode(&combined);
    let tag_b64 = STANDARD.encode(&tag);

    let signing_input = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        method.to_uppercase(),
        path,
        ts_sec,
        nonce,
        iv_b64,
        cipher_b64,
        tag_b64
    );

    let mut mac = <HmacSha256 as Mac>::new_from_slice(&mac_key).unwrap();
    mac.update(signing_input.as_bytes());
    let hmac_b64 = STANDARD.encode(mac.finalize().into_bytes());

    Ok(EncryptedEnvelope {
        nonce,
        ts: ts_sec,
        iv: iv_b64,
        ciphertext: cipher_b64,
        tag: tag_b64,
        hmac: hmac_b64,
    })
}

pub fn verify_and_decrypt(
    shared_secret: &[u8; 32],
    method: &str,
    path: &str,
    envelope: &EncryptedEnvelope,
) -> Result<String, String> {
    let mac_key = derive_subkey(shared_secret, b"awaken-hmac-sha256-v1");
    let signing_input = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        method.to_uppercase(),
        path,
        envelope.ts,
        envelope.nonce,
        envelope.iv,
        envelope.ciphertext,
        envelope.tag
    );

    let mut mac = <HmacSha256 as Mac>::new_from_slice(&mac_key).unwrap();
    mac.update(signing_input.as_bytes());
    let expected_mac = mac.finalize().into_bytes();
    let provided_mac = STANDARD
        .decode(&envelope.hmac)
        .map_err(|_| "HMAC base64 tidak valid.".to_string())?;

    if !constant_time_eq(expected_mac.as_slice(), &provided_mac) {
        return Err("Verifikasi tanda tangan HMAC-SHA256 gagal.".into());
    }

    let iv_bytes = STANDARD
        .decode(&envelope.iv)
        .map_err(|_| "IV base64 tidak valid.".to_string())?;
    let mut cipher_bytes = STANDARD
        .decode(&envelope.ciphertext)
        .map_err(|_| "Ciphertext base64 tidak valid.".to_string())?;
    let tag_bytes = STANDARD
        .decode(&envelope.tag)
        .map_err(|_| "Tag base64 tidak valid.".to_string())?;
    if iv_bytes.len() != 12 {
        return Err("Panjang IV harus 12 byte.".into());
    }
    cipher_bytes.extend_from_slice(&tag_bytes);

    let enc_key = derive_subkey(shared_secret, b"awaken-aes-256-gcm-v1");
    let cipher = Aes256Gcm::new_from_slice(&enc_key).map_err(|e| e.to_string())?;
    let clear = cipher
        .decrypt(Nonce::from_slice(&iv_bytes), cipher_bytes.as_slice())
        .map_err(|_| "Dekripsi AES-256-GCM gagal.".to_string())?;
    String::from_utf8(clear).map_err(|_| "Plaintext bukan UTF-8 valid.".into())
}

pub fn compute_ws_token(shared_secret: &[u8; 32], device_id: &str, ts: i64, nonce: &str) -> String {
    let mac_key = derive_subkey(shared_secret, b"awaken-hmac-sha256-v1");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(&mac_key).unwrap();
    mac.update(format!("WS|{device_id}|{ts}|{nonce}").as_bytes());
    URL_SAFE.encode(mac.finalize().into_bytes())
}

pub fn verify_ws_token(
    shared_secret: &[u8; 32],
    device_id: &str,
    ts: i64,
    nonce: &str,
    token_b64: &str,
) -> bool {
    let expected = compute_ws_token(shared_secret, device_id, ts, nonce);
    constant_time_eq(
        expected.trim_end_matches('=').as_bytes(),
        token_b64.trim_end_matches('=').as_bytes(),
    )
}

pub fn encrypt_backup_json(passphrase: &str, plaintext_json: &str) -> Result<String, String> {
    if passphrase.len() < 6 {
        return Err("Passphrase minimal 6 karakter.".into());
    }
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let iterations = 100_000u32;

    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, iterations, &mut key);

    let env = encrypt_and_sign(
        &key,
        "BACKUP",
        "/awaken/backup/v1",
        plaintext_json,
        chrono::Utc::now().timestamp(),
    )?;

    let out = serde_json::json!({
        "format": "awaken-encrypted-backup-v1",
        "salt": STANDARD.encode(salt),
        "iterations": iterations,
        "envelope": env,
    });
    Ok(out.to_string())
}

pub fn decrypt_backup_json(passphrase: &str, backup_json: &str) -> Result<String, String> {
    if passphrase.is_empty() {
        return Err("Passphrase tidak boleh kosong.".into());
    }
    let parsed: serde_json::Value =
        serde_json::from_str(backup_json).map_err(|_| "JSON backup tidak valid.".to_string())?;
    let iters_u64 = parsed["iterations"]
        .as_u64()
        .ok_or_else(|| "Iterasi KDF backup tidak valid.".to_string())?;
    if !(1_000..=500_000).contains(&iters_u64) {
        return Err("Iterasi KDF backup di luar batas aman.".into());
    }
    let iters = iters_u64 as u32;
    let salt = STANDARD
        .decode(parsed["salt"].as_str().unwrap_or(""))
        .map_err(|_| "Salt backup tidak valid.".to_string())?;
    if salt.len() != 16 {
        return Err("Panjang salt backup harus 16 byte.".into());
    }

    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, iters, &mut key);

    // Unified cross-platform envelope format (awaken-encrypted-backup-v1)
    if let Some(env_val) = parsed.get("envelope") {
        let env: EncryptedEnvelope = serde_json::from_value(env_val.clone())
            .map_err(|_| "Envelope backup tidak valid.".to_string())?;
        return verify_and_decrypt(&key, "BACKUP", "/awaken/backup/v1", &env)
            .map_err(|_| "Passphrase salah atau file backup rusak.".to_string());
    }

    // Backward-compatible legacy Desktop flat format (awaken_encrypted_backup_v1)
    let iv = STANDARD
        .decode(parsed["iv"].as_str().unwrap_or(""))
        .map_err(|_| "IV backup tidak valid.".to_string())?;
    let mut cipher_bytes = STANDARD
        .decode(parsed["ciphertext"].as_str().unwrap_or(""))
        .map_err(|_| "Ciphertext backup tidak valid.".to_string())?;
    let tag = STANDARD
        .decode(parsed["tag"].as_str().unwrap_or(""))
        .map_err(|_| "Tag backup tidak valid.".to_string())?;
    if iv.len() != 12 || tag.len() != 16 {
        return Err("Panjang IV/tag backup tidak valid.".into());
    }
    cipher_bytes.extend_from_slice(&tag);

    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let clear = cipher
        .decrypt(Nonce::from_slice(&iv), cipher_bytes.as_slice())
        .map_err(|_| "Passphrase salah atau file backup rusak.".to_string())?;
    String::from_utf8(clear).map_err(|_| "Isi backup bukan UTF-8.".into())
}

// -------------------------------------------------------------------------
// Secret Store (Windows Credential Manager via keyring; atomic fallback file only on failure)
// -------------------------------------------------------------------------
fn scrub_fallback_entry(fallback_path: &Path, key: &str) {
    let _guard = match SECRETS_FILE_LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if !fallback_path.exists() {
        return;
    }
    let mut map = read_fallback_map_unlocked(fallback_path);
    if map.remove(key).is_some() {
        if map.is_empty() {
            let _ = std::fs::remove_file(fallback_path);
        } else {
            let _ = write_fallback_map_atomic_unlocked(fallback_path, &map);
        }
    }
}

fn save_fallback_entry(fallback_path: &Path, key: &str, b64: String) -> Result<(), String> {
    let _guard = match SECRETS_FILE_LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if let Some(parent) = fallback_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut map = read_fallback_map_unlocked(fallback_path);
    map.insert(key.to_string(), b64);
    write_fallback_map_atomic_unlocked(fallback_path, &map)
}

fn read_fallback_entry(fallback_path: &Path, key: &str) -> Option<String> {
    let _guard = match SECRETS_FILE_LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    read_fallback_map_unlocked(fallback_path).remove(key)
}

pub fn save_peer_secret(fallback_path: &Path, device_id: &str, secret: &[u8; 32]) -> Result<(), String> {
    let b64 = STANDARD.encode(secret);
    let keyring_ok = keyring::Entry::new("com.nerium.awaken.desktop", device_id)
        .map(|e| e.set_password(&b64).is_ok())
        .unwrap_or(false);

    if keyring_ok {
        // Never persist plaintext fallback when Credential Manager succeeded; scrub stale entry.
        scrub_fallback_entry(fallback_path, device_id);
        return Ok(());
    }
    save_fallback_entry(fallback_path, device_id, b64)
}

pub fn read_peer_secret(fallback_path: &Path, device_id: &str) -> Option<[u8; 32]> {
    if let Ok(e) = keyring::Entry::new("com.nerium.awaken.desktop", device_id) {
        if let Ok(b64) = e.get_password() {
            if let Ok(bytes) = STANDARD.decode(&b64) {
                if bytes.len() == 32 {
                    let mut out = [0u8; 32];
                    out.copy_from_slice(&bytes);
                    return Some(out);
                }
            }
        }
    }
    let b64 = read_fallback_entry(fallback_path, device_id)?;
    let bytes = STANDARD.decode(b64).ok()?;
    if bytes.len() == 32 {
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes);
        return Some(out);
    }
    None
}

pub fn delete_peer_secret(fallback_path: &Path, device_id: &str) {
    if let Ok(e) = keyring::Entry::new("com.nerium.awaken.desktop", device_id) {
        let _ = e.delete_credential();
    }
    scrub_fallback_entry(fallback_path, device_id);
}

fn read_fallback_map_unlocked(path: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_fallback_map_atomic_unlocked(path: &Path, map: &HashMap<String, String>) -> Result<(), String> {
    use std::io::Write;
    let json = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(".secrets.json");
    let tmp_name = format!("{file_name}.tmp.{}.{}", std::process::id(), uuid::Uuid::new_v4());
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> Result<(), String> {
        let mut f = std::fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }
    Ok(())
}

pub fn save_named_secret(fallback_path: &Path, key: &str, value: &str) -> Result<(), String> {
    let b64 = STANDARD.encode(value.as_bytes());
    let keyring_ok = keyring::Entry::new("com.nerium.awaken.desktop", key)
        .map(|e| e.set_password(&b64).is_ok())
        .unwrap_or(false);

    if keyring_ok {
        scrub_fallback_entry(fallback_path, key);
        return Ok(());
    }
    save_fallback_entry(fallback_path, key, b64)
}

pub fn read_named_secret(fallback_path: &Path, key: &str) -> Option<String> {
    if let Ok(e) = keyring::Entry::new("com.nerium.awaken.desktop", key) {
        if let Ok(b64) = e.get_password() {
            if let Ok(bytes) = STANDARD.decode(&b64) {
                if let Ok(s) = String::from_utf8(bytes) {
                    return Some(s);
                }
            }
        }
    }
    let b64 = read_fallback_entry(fallback_path, key)?;
    let bytes = STANDARD.decode(b64).ok()?;
    String::from_utf8(bytes).ok()
}

pub fn delete_named_secret(fallback_path: &Path, key: &str) {
    if let Ok(e) = keyring::Entry::new("com.nerium.awaken.desktop", key) {
        let _ = e.delete_credential();
    }
    scrub_fallback_entry(fallback_path, key);
}

pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}••••{suffix}")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
