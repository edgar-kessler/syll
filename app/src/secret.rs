//! API key storage backed by the OS keychain via `velt::secrets`
//! (macOS Keychain, Windows Credential Manager, Linux Secret Service).
use anyhow::Result;

const SERVICE: &str = syll::data::APP_ID;

fn account(provider_id: &str) -> String {
    format!("ai/{provider_id}")
}

pub fn read(provider_id: &str) -> Option<String> {
    if provider_id.trim().is_empty() {
        return None;
    }
    velt::secrets::get(SERVICE, &account(provider_id))
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
}

pub fn write(provider_id: &str, value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        return delete(provider_id);
    }
    velt::secrets::set(SERVICE, &account(provider_id), value)
        .map_err(|e| anyhow::anyhow!("Couldn't save API key in keychain: {e}"))
}

pub fn delete(provider_id: &str) -> Result<()> {
    let _ = velt::secrets::delete(SERVICE, &account(provider_id));
    Ok(())
}

pub fn exists(provider_id: &str) -> bool {
    read(provider_id).is_some()
}
