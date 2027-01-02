//! A finished document of [`crate::pdf`] encrypted with AES-256 (ISO 32000-2, standard security handler of
//! revision 6): a password to open it, or for reading only. The encryption is that of `lopdf`.

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions, StringFormat};
use openecraft_i18n::tr;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a reader may do with the document.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Protection<'a> {
    /// Readers refuse changes, comments and filled fields; printing and copying stay allowed.
    pub read_only: bool,
    /// Asked when the document is opened; empty: anyone opens it.
    pub password: &'a str,
}

/// The most characters a password has.
const LONGEST: usize = 127;

impl Protection<'_> {
    pub fn is_none(&self) -> bool {
        *self == Protection::default()
    }

    /// Letters beyond ASCII have several encodings; a reader that takes another one would not open the document.
    pub fn check(&self) -> Result<(), String> {
        if self.password.len() > LONGEST || !self.password.chars().all(|c| matches!(c, ' '..='~')) {
            return Err(tr("The password of a PDF takes up to 127 letters, digits and signs of the English keyboard").into());
        }
        Ok(())
    }

    fn permissions(&self) -> Permissions {
        if self.read_only {
            Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY | Permissions::COPYABLE | Permissions::COPYABLE_FOR_ACCESSIBILITY
        } else {
            Permissions::all()
        }
    }
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// The document `pdf` of [`crate::pdf`] (none of PDF/A, which forbids encryption) with the protection. Of a document for
/// reading only nobody has the password that lifts it: it is random and not kept.
pub fn protect(pdf: &str, protection: Protection) -> Result<Vec<u8>, String> {
    let (mut doc, _) = encrypted(pdf, protection)?;
    let mut out = Vec::with_capacity(pdf.len() + pdf.len() / 16);
    doc.save_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// As [`protect`], in the order of fast web view.
pub fn protect_for_web(pdf: &str, protection: Protection) -> Result<Vec<u8>, String> {
    let (doc, state) = encrypted(pdf, protection)?;
    crate::linear::linearized(doc, Some(&state))
}

fn encrypted(pdf: &str, protection: Protection) -> Result<(Document, EncryptionState), String> {
    protection.check()?;
    let failed = |e: lopdf::Error| e.to_string();
    let mut doc = Document::load_mem(pdf.as_bytes()).map_err(failed)?;
    // The scheme came with the extension level 8 of PDF 1.7, before PDF 2.0.
    doc.version = "1.7".into();
    let extension = dictionary! { "BaseVersion" => "1.7", "ExtensionLevel" => 8 };
    doc.catalog_mut().map_err(failed)?.set("Extensions", dictionary! { "ADBE" => extension });
    let id = Object::String(random::<16>()?.to_vec(), StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let owner: String = random::<32>()?.iter().map(|b| format!("{b:02x}")).collect();
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &random::<32>()?,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: protection.password,
        permissions: protection.permissions(),
    })
    .map_err(failed)?;
    doc.encrypt(&state).map_err(failed)?;
    Ok((doc, state))
}

#[cfg(test)]
mod tests;
