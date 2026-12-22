use std::path::{Path, PathBuf};
use tg_core::ipc::{AddAccountRequest, UpdateAccountRequest};
use tg_core::models::AccountSlot;

pub struct AccountManager {
    pub data_dir: PathBuf,
    pub accounts: Vec<AccountSlot>,
}

pub fn is_valid_account_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !id.contains("..")
}

impl AccountManager {
    pub fn load_or_init(data_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;

        let accounts_file = data_dir.join("accounts.json");
        let mut accounts = if accounts_file.exists() {
            let content = std::fs::read_to_string(&accounts_file)?;
            match serde_json::from_str::<Vec<AccountSlot>>(&content) {
                Ok(parsed) => parsed,
                Err(err) => {
                    let backup = data_dir.join("accounts.json.corrupt");
                    tracing::error!(
                        "Failed to parse accounts.json ({err}); backing up to {}",
                        backup.display()
                    );
                    let _ = std::fs::copy(&accounts_file, &backup);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        if accounts.is_empty() {
            let default_slot = AccountSlot {
                id: "default".to_string(),
                display_name: "Основной аккаунт".to_string(),
                username: None,
                phone_masked: None,
                user_id: None,
                dc_id: None,
                is_premium: false,
                background_sync_24_7: true,
                is_active: true,
                created_at: 0,
            };
            accounts.push(default_slot);
            write_accounts_atomic(&accounts_file, &accounts)?;
        }

        // Ensure at least one account is active
        if !accounts.iter().any(|a| a.is_active) {
            if let Some(first) = accounts.first_mut() {
                first.is_active = true;
            }
            write_accounts_atomic(&accounts_file, &accounts)?;
        }

        Ok(Self { data_dir, accounts })
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let accounts_file = self.data_dir.join("accounts.json");
        write_accounts_atomic(&accounts_file, &self.accounts)
    }

    pub fn list_accounts(&self) -> Vec<AccountSlot> {
        self.accounts.clone()
    }

    pub fn active_account(&self) -> AccountSlot {
        self.accounts
            .iter()
            .find(|a| a.is_active)
            .cloned()
            .or_else(|| self.accounts.first().cloned())
            .unwrap_or_else(|| AccountSlot {
                id: "default".to_string(),
                display_name: "Основной аккаунт".to_string(),
                username: None,
                phone_masked: None,
                user_id: None,
                dc_id: None,
                is_premium: false,
                background_sync_24_7: true,
                is_active: true,
                created_at: 0,
            })
    }

    pub fn paths_for(&self, account_id: &str) -> (PathBuf, PathBuf, PathBuf) {
        if !is_valid_account_id(account_id) || account_id == "default" {
            (
                self.data_dir.join("mirage.db"),
                self.data_dir.join("mirage.session"),
                self.data_dir.join("media_vault"),
            )
        } else {
            let base = self.data_dir.join("accounts").join(account_id);
            (
                base.join("mirage.db"),
                base.join("mirage.session"),
                base.join("media_vault"),
            )
        }
    }

    pub fn add_account(&mut self, req: AddAccountRequest) -> anyhow::Result<AccountSlot> {
        let id = format!("acc_{}", uuid::Uuid::new_v4().simple());
        let (db_path, _session_path, media_root) = self.paths_for(&id);
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::create_dir_all(&media_root)?;

        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let slot = AccountSlot {
            id,
            display_name: req.display_name,
            username: req.username,
            phone_masked: None,
            user_id: None,
            dc_id: None,
            is_premium: false,
            background_sync_24_7: req.background_sync_24_7,
            is_active: false,
            created_at,
        };

        self.accounts.push(slot.clone());
        self.save()?;
        Ok(slot)
    }

    pub fn activate_account(&mut self, account_id: &str) -> anyhow::Result<AccountSlot> {
        if !is_valid_account_id(account_id) {
            anyhow::bail!("Invalid account_id: path traversal or invalid characters detected");
        }
        if !self.accounts.iter().any(|a| a.id == account_id) {
            anyhow::bail!("Account '{}' not found", account_id);
        }

        for acc in &mut self.accounts {
            acc.is_active = acc.id == account_id;
        }
        self.save()?;
        Ok(self.active_account())
    }

    pub fn update_account(
        &mut self,
        account_id: &str,
        req: UpdateAccountRequest,
    ) -> anyhow::Result<AccountSlot> {
        if !is_valid_account_id(account_id) {
            anyhow::bail!("Invalid account_id: path traversal or invalid characters detected");
        }
        let acc = self
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(|| anyhow::anyhow!("Account '{}' not found", account_id))?;

        if let Some(name) = req.display_name {
            acc.display_name = name;
        }
        if let Some(bg) = req.background_sync_24_7 {
            acc.background_sync_24_7 = bg;
        }

        let updated = acc.clone();
        self.save()?;
        Ok(updated)
    }

    pub fn update_active_profile(
        &mut self,
        full_name: String,
        username: Option<String>,
        phone_masked: Option<String>,
        user_id: i64,
        is_premium: bool,
    ) -> anyhow::Result<AccountSlot> {
        let active = if let Some(idx) = self.accounts.iter().position(|a| a.is_active) {
            &mut self.accounts[idx]
        } else if let Some(first) = self.accounts.first_mut() {
            first
        } else {
            anyhow::bail!("No active account slot found");
        };

        active.display_name = full_name;
        active.username = username;
        if phone_masked.is_some() {
            active.phone_masked = phone_masked;
        }
        active.user_id = Some(user_id);
        active.is_premium = is_premium;

        let slot = active.clone();
        self.save()?;
        Ok(slot)
    }

    pub fn remove_account(&mut self, account_id: &str) -> anyhow::Result<bool> {
        if !is_valid_account_id(account_id) {
            anyhow::bail!("Invalid account_id: path traversal or invalid characters detected");
        }
        if self.accounts.len() <= 1 {
            anyhow::bail!("Cannot remove the last remaining account");
        }

        let pos = self.accounts.iter().position(|a| a.id == account_id);
        if let Some(idx) = pos {
            let was_active = self.accounts[idx].is_active;
            self.accounts.remove(idx);
            if was_active && !self.accounts.is_empty() {
                self.accounts[0].is_active = true;
            }
            self.save()?;
            if account_id != "default" {
                let account_dir = self.data_dir.join("accounts").join(account_id);
                if account_dir.exists() {
                    let _ = std::fs::remove_dir_all(&account_dir);
                }
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

fn write_accounts_atomic(accounts_file: &Path, accounts: &[AccountSlot]) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(accounts)?;
    crate::config::atomic_write_file(accounts_file, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_update_active_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mgr = AccountManager::load_or_init(tmp.path()).unwrap();
        let active = mgr.active_account();
        assert_eq!(active.display_name, "Основной аккаунт");
        assert!(active.username.is_none());

        let updated = mgr
            .update_active_profile(
                "Pavel Durov".to_string(),
                Some("durov".to_string()),
                Some("+1-***-777".to_string()),
                7770001,
                true,
            )
            .unwrap();

        assert_eq!(updated.display_name, "Pavel Durov");
        assert_eq!(updated.username.as_deref(), Some("durov"));
        assert_eq!(updated.phone_masked.as_deref(), Some("+1-***-777"));
        assert_eq!(updated.user_id, Some(7770001));
        assert!(updated.is_premium);

        // Reload from disk to verify persistence
        let mgr_reloaded = AccountManager::load_or_init(tmp.path()).unwrap();
        let active_reloaded = mgr_reloaded.active_account();
        assert_eq!(active_reloaded.display_name, "Pavel Durov");
        assert_eq!(active_reloaded.username.as_deref(), Some("durov"));
        assert_eq!(active_reloaded.user_id, Some(7770001));
        assert!(active_reloaded.is_premium);
    }
}
