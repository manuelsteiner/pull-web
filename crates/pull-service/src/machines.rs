//! Espresso machines. The one secret here is the BLE token the hub and the
//! iOS app need to talk to the machine (a La Marzocco Micra: 64 characters,
//! from Apollo 2's `lmtoken`). Machine settings stay on the machine.

use pull_store::Machine;

use crate::{Error, Event, Pull, Result};

/// The fields a client may set; `None` = leave as is.
#[derive(Default, Clone)]
pub struct MachineInput {
    pub name: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    /// `Some(None)` clears the token.
    pub ble_token: Option<Option<String>>,
    pub note: Option<String>,
    /// Archive (`true`) or bring back (`false`).
    pub archived: Option<bool>,
    /// The drawing's key; empty is automatic.
    pub picture: Option<String>,
}

impl std::fmt::Debug for MachineInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MachineInput").field("name", &self.name).field("model", &self.model).field("serial", &self.serial).field("ble_token", &self.ble_token.as_ref().map(|t| t.as_ref().map(|_| "<set>"))).field("note", &self.note).field("archived", &self.archived).field("picture", &self.picture).finish()
    }
}

fn note_text(v: &str) -> Result<String> {
    let v = v.trim();
    if v.chars().count() > 200 {
        return Err(Error::Invalid("The note is too long (200 characters at most).".into()));
    }
    Ok(v.to_owned())
}

fn text(v: &str, what: &str, required: bool) -> Result<String> {
    let v = v.trim();
    if required && v.is_empty() {
        return Err(Error::Invalid(format!("The {what} is missing.")));
    }
    if v.chars().count() > 60 {
        return Err(Error::Invalid(format!("The {what} is too long (60 characters at most).")));
    }
    Ok(v.to_owned())
}

/// 64 printable ASCII characters, no spaces. Never echoed in the error.
pub fn check_ble_token(t: &str) -> Result<String> {
    let t = t.trim();
    if t.len() != 64 || !t.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::Invalid(format!(
            "A BLE token is 64 characters without spaces; this one has {}.",
            t.chars().count()
        )));
    }
    Ok(t.to_owned())
}

impl Pull {
    pub async fn machines(&self) -> Result<Vec<Machine>> {
        Ok(self.store().machines().await?)
    }

    pub async fn machine(&self, id: &str) -> Result<Machine> {
        Ok(self.store().machine(id).await?)
    }

    pub async fn create_machine(&self, m: &MachineInput) -> Result<Machine> {
        let name = text(m.name.as_deref().unwrap_or(""), "name", true)?;
        let model = text(m.model.as_deref().unwrap_or(""), "model", false)?;
        let serial = text(m.serial.as_deref().unwrap_or(""), "serial number", false)?;
        let token = match m.ble_token.clone().flatten().filter(|t| !t.trim().is_empty()) {
            Some(t) => Some(check_ble_token(&t)?),
            None => None,
        };
        let note = note_text(m.note.as_deref().unwrap_or(""))?;
        let picture = m.picture.as_deref().map(|k| pull_domain::pictures::check(pull_domain::pictures::Kind::Machine, k)).transpose().map_err(|e| Error::Invalid(e.0))?.flatten();
        let mut made = self.store().create_machine(&name, &model, &serial, &note, token.as_deref()).await?;
        if picture.is_some() {
            self.store().set_picture(pull_domain::pictures::Kind::Machine, &made.id, picture, None).await?;
            made = self.store().machine(&made.id).await?;
        }
        self.emit(Event::MachineChanged(made.id.clone()));
        Ok(made)
    }

    pub async fn update_machine(&self, id: &str, m: &MachineInput) -> Result<Machine> {
        let cur = self.store().machine(id).await?;
        let name = match &m.name { Some(v) => text(v, "name", true)?, None => cur.name };
        let model = match &m.model { Some(v) => text(v, "model", false)?, None => cur.model };
        let serial = match &m.serial { Some(v) => text(v, "serial number", false)?, None => cur.serial };
        let token = match &m.ble_token {
            Some(Some(t)) => Some(Some(check_ble_token(t)?)),
            Some(None) => Some(None),
            None => None,
        };
        let note = match &m.note { Some(v) => note_text(v)?, None => cur.note };
        let picture = m.picture.as_deref().map(|k| pull_domain::pictures::check(pull_domain::pictures::Kind::Machine, k)).transpose().map_err(|e| Error::Invalid(e.0))?;
        self.store().update_machine(id, &name, &model, &serial, &note).await?;
        if let Some(k) = picture {
            self.store().set_picture(pull_domain::pictures::Kind::Machine, id, k, None).await?;
        }
        if let Some(t) = token {
            self.store().set_machine_token(id, t.as_deref()).await?;
        }
        if let Some(a) = m.archived {
            self.store().archive_machine(id, a).await?;
        }
        self.emit(Event::MachineChanged(id.to_owned()));
        Ok(self.store().machine(id).await?)
    }

    pub async fn delete_machine(&self, id: &str) -> Result<()> {
        self.store().delete_machine(id).await?;
        self.emit(Event::MachineChanged(id.to_owned()));
        Ok(())
    }

    /// Which machine a hub controls; `None` = the only machine, if there is one.
    pub async fn set_hub_machine(&self, hub_id: &str, machine_id: Option<&str>) -> Result<()> {
        if let Some(m) = machine_id {
            self.store().machine(m).await?;
        }
        self.store().set_hub_machine(hub_id, machine_id).await?;
        self.emit(Event::MachineChanged(machine_id.unwrap_or_default().to_owned()));
        Ok(())
    }

    /// The machine a hub controls: its own pick, else the only one.
    pub async fn hub_machine(&self, machine_id: Option<&str>) -> Result<Option<Machine>> {
        if let Some(id) = machine_id {
            match self.store().machine(id).await {
                Ok(m) => return Ok(Some(m)),
                Err(pull_store::Error::NotFound) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let all = self.store().machines().await?;
        Ok(if all.len() == 1 { all.into_iter().next() } else { None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_64_printable() {
        let ok = "a".repeat(64);
        assert_eq!(check_ble_token(&format!(" {ok}\n")).unwrap(), ok);
        assert!(check_ble_token(&"a".repeat(63)).is_err());
        assert!(check_ble_token(&format!("{} b", "a".repeat(62))).is_err());
        let e = check_ble_token("secretsecret").unwrap_err().to_string();
        assert!(!e.contains("secret"), "{e}");
    }
}
