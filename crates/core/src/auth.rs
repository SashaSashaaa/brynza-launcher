use crate::{Error, Result};
use md5::{Digest, Md5};

/// Дані гравця, які отримує гра. Microsoft і ely.by додадуться на етапах 2–3.
#[derive(Clone)]
pub struct Session {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: &'static str,
}

/// Токен ніколи не потрапляє у налагоджувальний вивід.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("name", &self.name)
            .field("uuid", &self.uuid)
            .field("access_token", &"<приховано>")
            .finish()
    }
}

pub fn validate_nickname(name: &str) -> Result<()> {
    let ok = (3..=16).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidNickname)
    }
}

/// Той самий UUID, який сервер з `online-mode=false` призначить цьому ніку,
/// тож інвентар в одиночній грі й на LAN не «загубиться».
pub fn offline_uuid(name: &str) -> String {
    let mut b: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

pub fn offline_session(name: &str) -> Result<Session> {
    validate_nickname(name)?;
    Ok(Session {
        name: name.to_string(),
        uuid: offline_uuid(name),
        access_token: "0".to_string(),
        user_type: "legacy",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_matches_vanilla_server() {
        // UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    #[test]
    fn nickname_rules() {
        for ok in ["abc", "Taras_2026", "a234567890123456"] {
            assert!(validate_nickname(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "ab",
            "a2345678901234567",
            "два слова",
            "Тарас",
            "a b c",
            "x-y-z",
        ] {
            assert!(validate_nickname(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn debug_hides_token() {
        let mut s = offline_session("Player").unwrap();
        s.access_token = "SECRET".into();
        assert!(!format!("{s:?}").contains("SECRET"));
    }
}
