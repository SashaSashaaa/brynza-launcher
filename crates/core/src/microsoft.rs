use crate::auth::Session;
use crate::download::Downloader;
use crate::ely::{dashed, Profile, Ready};
use crate::instances::now;
use crate::versions::parse;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// ID застосунку з Azure задається під час збірки; без нього вхід вимкнено.
pub const CLIENT_ID: Option<&str> = option_env!("BRYNZA_MS_CLIENT_ID");
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub refresh: String,
    pub access: String,
    pub expires: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCode {
    #[serde(skip_serializing)]
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

pub struct Microsoft<'a> {
    pub dl: &'a Downloader,
    pub client_id: String,
    pub oauth: String,
    pub xbl: String,
    pub xsts: String,
    pub services: String,
}

impl<'a> Microsoft<'a> {
    pub fn new(dl: &'a Downloader) -> Result<Self> {
        let id = CLIENT_ID.filter(|s| !s.is_empty());
        let id = id.ok_or_else(|| Error::Auth("Microsoft sign-in is not enabled in this build yet.".into()))?;
        Ok(Microsoft {
            dl,
            client_id: id.into(),
            oauth: "https://login.microsoftonline.com/consumers/oauth2/v2.0".into(),
            xbl: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            services: "https://api.minecraftservices.com".into(),
        })
    }

    pub async fn start(&self) -> Result<DeviceCode> {
        let (status, b) = self
            .dl
            .post_form(
                &format!("{}/devicecode", self.oauth),
                &[("client_id", &self.client_id), ("scope", SCOPE)],
            )
            .await?;
        self.ok(status, &b)?;
        parse("the Microsoft sign-in code", &b)
    }

    /// Чекає, поки користувач підтвердить код у браузері.
    pub async fn wait(&self, code: &DeviceCode) -> Result<(Profile, Tokens)> {
        let end = now() + code.expires_in as i64;
        let mut pause = code.interval;
        while now() < end {
            tokio::time::sleep(std::time::Duration::from_secs(pause)).await;
            let form = [
                ("client_id", self.client_id.as_str()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", &code.device_code),
            ];
            let (status, b) = match self.dl.post_form(&format!("{}/token", self.oauth), &form).await {
                Err(e) if e.is_connectivity() => continue,
                r => r?,
            };
            let v: Value = parse("the Microsoft response", &b)?;
            match v["error"].as_str() {
                None if status == 200 => return self.finish(&v).await,
                Some("authorization_pending") => {}
                Some("slow_down") => pause += 5,
                Some("authorization_declined") => return Err(Error::Auth("Sign-in cancelled.".into())),
                Some("expired_token") => break,
                _ => return Err(Error::Auth("Microsoft rejected the sign-in.".into())),
            }
        }
        Err(Error::Auth("The sign-in timed out. Try again.".into()))
    }

    pub async fn prepare(&self, profile: &Profile, tokens: &Tokens) -> Result<(Ready, Option<Tokens>)> {
        let session = |p: &Profile, t: &str, kind| Session {
            name: p.name.clone(),
            uuid: p.uuid.clone(),
            access_token: t.into(),
            user_type: kind,
        };
        if tokens.expires > now() + 300 {
            return Ok((
                Ready::Online(session(profile, &tokens.access, "msa"), profile.clone()),
                None,
            ));
        }
        let form = [
            ("client_id", self.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", &tokens.refresh),
            ("scope", SCOPE),
        ];
        let fresh = async {
            let (status, b) = self.dl.post_form(&format!("{}/token", self.oauth), &form).await?;
            if (400..429).contains(&status) {
                return Err(Error::SessionExpired);
            }
            self.ok(status, &b)?;
            self.finish(&parse("the Microsoft response", &b)?).await
        };
        match fresh.await {
            Ok((p, t)) => Ok((Ready::Online(session(&p, &t.access, "msa"), p), Some(t))),
            Err(e) if e.is_connectivity() => Ok((Ready::Unreachable(session(profile, "0", "legacy")), None)),
            Err(e) => Err(e),
        }
    }

    async fn finish(&self, oauth: &Value) -> Result<(Profile, Tokens)> {
        let field = |v: &Value, k: &str| {
            v[k].as_str()
                .map(String::from)
                .ok_or_else(|| Error::Auth("Incomplete Microsoft response.".into()))
        };
        let ms = field(oauth, "access_token")?;
        let body = json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms}")},
            "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"});
        let (status, b) = self.dl.post_json(&self.xbl, &body).await?;
        self.ok(status, &b)?;
        let xbl: Value = parse("the Xbox response", &b)?;
        let body = json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [field(&xbl, "Token")?]},
            "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"});
        let (status, b) = self.dl.post_json(&self.xsts, &body).await?;
        let xsts: Value = parse("the Xbox response", &b)?;
        if status == 401 {
            return Err(Error::Auth(
                match xsts["XErr"].as_u64() {
                    Some(2148916233) => "This Microsoft account has no Xbox profile. Create one at xbox.com.",
                    Some(2148916235) => "Xbox Live is not available in your country.",
                    Some(2148916236 | 2148916237) => "Age verification is required at xbox.com.",
                    Some(2148916238) => "A child account must be added to a Microsoft family group.",
                    _ => "Xbox Live rejected the sign-in.",
                }
                .into(),
            ));
        }
        self.ok(status, &b)?;
        let hash = xsts["DisplayClaims"]["xui"][0]["uhs"].as_str().unwrap_or("");
        let body = json!({"identityToken": format!("XBL3.0 x={hash};{}", field(&xsts, "Token")?)});
        let (status, b) = self
            .dl
            .post_json(&format!("{}/authentication/login_with_xbox", self.services), &body)
            .await?;
        if status == 403 {
            return Err(Error::Auth(
                "Mojang has not approved this launcher's access to the Minecraft API yet.".into(),
            ));
        }
        self.ok(status, &b)?;
        let mc: Value = parse("the Minecraft response", &b)?;
        let access = field(&mc, "access_token")?;
        let (status, b) = self
            .dl
            .get_auth(&format!("{}/minecraft/profile", self.services), &access)
            .await?;
        if status == 404 {
            return Err(Error::Auth("This account does not own Minecraft: Java Edition.".into()));
        }
        self.ok(status, &b)?;
        let p: Value = parse("the Minecraft profile", &b)?;
        let profile = Profile {
            uuid: dashed(&field(&p, "id")?)?,
            name: field(&p, "name")?,
        };
        let expires = now() + mc["expires_in"].as_i64().unwrap_or(0);
        Ok((
            profile,
            Tokens {
                refresh: field(oauth, "refresh_token")?,
                access,
                expires,
            },
        ))
    }

    pub async fn upload_skin(&self, token: &str, png: Vec<u8>, slim: bool) -> Result<()> {
        let url = format!("{}/minecraft/profile/skins", self.services);
        let (status, b) = self
            .dl
            .post_skin(&url, token, png, if slim { "slim" } else { "classic" })
            .await?;
        self.ok(status, &b)
    }

    fn ok(&self, status: u16, _body: &[u8]) -> Result<()> {
        match status {
            200..=299 => Ok(()),
            401 => Err(Error::Auth("Your Microsoft session has expired. Sign in again.".into())),
            _ => Err(Error::Http {
                host: "Microsoft".into(),
                status,
            }),
        }
    }
}
