//! Вхід через ely.by (протокол Yggdrasil).
use crate::auth::Session;
use crate::download::Downloader;
use crate::versions::parse;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const AUTH_URL: &str = "https://authserver.ely.by/auth";

/// Публічна частина акаунта: зберігається в базі.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// UUID з дефісами.
    pub uuid: String,
    pub name: String,
}

/// Таємна частина: лише системне сховище. Навмисно без `Debug`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    pub client_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
    client_token: String,
    selected_profile: Option<RawProfile>,
}

#[derive(Deserialize)]
struct RawProfile {
    id: String,
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ErrorBody {
    error_message: String,
}

pub struct Ely<'a> {
    pub dl: &'a Downloader,
    pub base: String,
}

/// Результат підготовки входу перед запуском гри.
pub enum Ready {
    Online(Session, Profile),
    /// Сервіс недоступний: гра піде офлайн під тим самим ніком і UUID.
    Unreachable(Session),
}

impl<'a> Ely<'a> {
    pub fn new(dl: &'a Downloader) -> Self {
        Ely {
            dl,
            base: AUTH_URL.into(),
        }
    }

    pub async fn login(
        &self,
        login: &str,
        password: &str,
        code: Option<&str>,
        client_token: &str,
    ) -> Result<(Profile, Tokens)> {
        // Код двофакторного захисту ely.by приймає разом із паролем.
        let secret = match code {
            Some(c) => format!("{password}:{}", c.trim()),
            None => password.to_string(),
        };
        let body = json!({
            "username": login.trim(), "password": secret,
            "clientToken": client_token, "requestUser": false,
        });
        match self.call("authenticate", &body).await {
            Err(Error::TwoFactorRequired | Error::BadCredentials) if code.is_some() => {
                Err(Error::Auth("Wrong confirmation code.".into()))
            }
            Err(e) => Err(e),
            Ok(bytes) => {
                let (profile, tokens) = read_auth(&bytes)?;
                let profile = profile.ok_or_else(|| Error::Auth("ely.by did not return a player profile.".into()))?;
                Ok((profile, tokens))
            }
        }
    }

    /// Перевіряє токен і за потреби оновлює його.
    pub async fn prepare(&self, profile: &Profile, tokens: &Tokens) -> Result<(Ready, Option<Tokens>)> {
        let pair = json!({"accessToken": tokens.access_token, "clientToken": tokens.client_token});
        let (profile, tokens) = match self.call("validate", &pair).await {
            Ok(_) => (profile.clone(), tokens.clone()),
            Err(e) if e.is_connectivity() => return Ok((Ready::Unreachable(offline(profile)), None)),
            Err(_) => match self.call("refresh", &pair).await {
                Ok(bytes) => {
                    let (fresh, tokens) = read_auth(&bytes)?;
                    (fresh.unwrap_or_else(|| profile.clone()), tokens)
                }
                Err(e) if e.is_connectivity() => return Ok((Ready::Unreachable(offline(profile)), None)),
                Err(_) => return Err(Error::SessionExpired),
            },
        };
        let session = Session {
            name: profile.name.clone(),
            uuid: profile.uuid.clone(),
            access_token: tokens.access_token.clone(),
            user_type: "mojang",
        };
        Ok((Ready::Online(session, profile), Some(tokens)))
    }

    pub async fn logout(&self, tokens: &Tokens) -> Result<()> {
        let pair = json!({"accessToken": tokens.access_token, "clientToken": tokens.client_token});
        self.call("invalidate", &pair).await.map(|_| ())
    }

    async fn call(&self, method: &str, body: &serde_json::Value) -> Result<Vec<u8>> {
        let url = format!("{}/{method}", self.base);
        let (status, bytes) = self.dl.post_json(&url, body).await?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        if status >= 500 || status == 429 {
            return Err(Error::Http {
                host: "ely.by".into(),
                status,
            });
        }
        let text = serde_json::from_slice::<ErrorBody>(&bytes)
            .unwrap_or_default()
            .error_message;
        let lower = text.to_lowercase();
        Err(if lower.contains("two factor") {
            Error::TwoFactorRequired
        } else if lower.contains("invalid credentials") {
            Error::BadCredentials
        } else if text.is_empty() {
            Error::Http {
                host: "ely.by".into(),
                status,
            }
        } else {
            Error::Auth(format!("ely.by refused the sign-in: {text}"))
        })
    }
}

fn offline(profile: &Profile) -> Session {
    Session {
        name: profile.name.clone(),
        uuid: profile.uuid.clone(),
        access_token: "0".into(),
        user_type: "legacy",
    }
}

fn read_auth(bytes: &[u8]) -> Result<(Option<Profile>, Tokens)> {
    let r: AuthResponse = parse("the ely.by response", bytes)?;
    let profile = match r.selected_profile {
        Some(p) => Some(Profile {
            uuid: dashed(&p.id)?,
            name: p.name,
        }),
        None => None,
    };
    let tokens = Tokens {
        access_token: r.access_token,
        client_token: r.client_token,
    };
    Ok((profile, tokens))
}

pub(crate) fn dashed(id: &str) -> Result<String> {
    let h: String = id.chars().filter(|c| *c != '-').collect();
    if h.len() != 32 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Auth("ely.by returned an invalid UUID.".into()));
    }
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}
