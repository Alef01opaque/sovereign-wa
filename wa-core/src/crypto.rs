use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Key material container with automatic zeroization on drop.
/// Ensures sensitive keys never linger in device memory.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SecureKey {
    key_bytes: [u8; 32],
}

impl SecureKey {
    pub fn from_slice(slice: &[u8]) -> Result<Self, &'static str> {
        if slice.len() != 32 {
            return Err("Invalid key length: must be 32 bytes for AES-256");
        }
        let mut key_bytes = [0u8; 32];
        key_bytes.copy_from_slice(slice);
        Ok(Self { key_bytes })
    }

    pub fn encrypt(&self, plaintext: &[u8], nonce_bytes: &[u8; 12]) -> Result<Vec<u8>, &'static str> {
        let cipher = Aes256Gcm::new_from_slice(&self.key_bytes)
            .map_err(|_| "Failed to initialize cipher")?;
        let nonce = Nonce::from_slice(nonce_bytes);
        cipher.encrypt(nonce, plaintext)
            .map_err(|_| "Encryption failure")
    }

    pub fn decrypt(&self, ciphertext: &[u8], nonce_bytes: &[u8; 12]) -> Result<Vec<u8>, &'static str> {
        let cipher = Aes256Gcm::new_from_slice(&self.key_bytes)
            .map_err(|_| "Failed to initialize cipher")?;
        let nonce = Nonce::from_slice(nonce_bytes);
        cipher.decrypt(nonce, ciphertext)
            .map_err(|_| "Decryption failure")
    }
}
