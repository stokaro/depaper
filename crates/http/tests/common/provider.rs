//! A self-contained OpenID Connect service. A new key exists for the life
//! of the fixture. The browser never has to leave the test process.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openidconnect::PrivateSigningKey;
use openidconnect::core::{CoreEdDsaPrivateSigningKey, CoreJwsSigningAlgorithm};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use url::Url;

pub struct Provider {
    public: bool,
    issuer: String,
    responses: Arc<Mutex<BTreeMap<String, Value>>>,
    key: CoreEdDsaPrivateSigningKey,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Provider {
    pub async fn start() -> Self {
        Self::with_issuer(false).await
    }

    pub async fn with_issuer(slash: bool) -> Self {
        Self::serve(slash, false).await
    }

    pub async fn public() -> Self {
        Self::serve(false, true).await
    }

    async fn serve(slash: bool, public: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let published = if slash {
            format!("{issuer}/")
        } else {
            issuer.clone()
        };
        let pem = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519)
            .unwrap()
            .serialize_pem();
        let key = CoreEdDsaPrivateSigningKey::from_ed25519_pem(&pem, None).unwrap();
        let mut discovery = json!({
            "issuer": published, "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"), "jwks_uri": format!("{issuer}/keys"),
            "userinfo_endpoint": format!("{issuer}/about"),
            "response_types_supported": ["code"], "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["EdDSA"],
            "token_endpoint_auth_methods_supported": ["client_secret_post"]
        });
        if public {
            discovery["token_endpoint_auth_methods_supported"] = json!(["none"]);
        }
        let keys = json!({"keys": [key.as_verification_key()]});
        let responses = Arc::new(Mutex::new(BTreeMap::<String, Value>::new()));
        let pending = Arc::clone(&responses);
        let token = move |body: String| async move {
            use ring::digest::{SHA256, digest};
            let fields: BTreeMap<_, _> = form_urlencoded::parse(body.as_bytes())
                .into_owned()
                .collect();
            let response = pending.lock().unwrap().remove(&fields["code"]).unwrap();
            assert_eq!(fields["client_id"], "archive");
            if public {
                assert!(!fields.contains_key("client_secret"));
            } else {
                assert_eq!(fields["client_secret"], "invented-client-secret");
            }
            assert_eq!(response["callback"], fields["redirect_uri"]);
            assert_eq!(
                response["challenge"],
                URL_SAFE_NO_PAD.encode(digest(&SHA256, fields["code_verifier"].as_bytes()))
            );
            Json(
                json!({"access_token":"sample", "token_type":"Bearer", "id_token": response["id_token"]}),
            )
        };
        let about = || async {
            Json(json!({"sub":"001", "groups":["team"], "amr":["mfa"], "preferred_username":"Pat"}))
        };
        let router = Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(move || async move { Json(discovery) }),
            )
            .route("/keys", get(move || async move { Json(keys) }))
            .route("/token", post(token))
            .route("/about", get(about));
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            public,
            issuer: published,
            responses,
            key,
            task,
        }
    }

    pub fn configuration(&self) -> String {
        let server = if self.issuer.ends_with('/') {
            format!("{}.well-known/openid-configuration", self.issuer)
        } else {
            self.issuer.clone()
        };
        let secret = if self.public {
            ""
        } else {
            "invented-client-secret"
        };
        json!({"openid_connect":{
            "OAUTH_PKCE_ENABLED":true,
            "APPS":[{"provider_id":"mill", "name":"The mill", "client_id":"archive",
                     "secret":secret, "settings":{"server_url":server}}]
        }})
        .to_string()
    }

    /// Issue a response for the given browser visit.
    pub fn answer(&self, address: &str, mut changes: Value) -> String {
        let url = Url::parse(address).unwrap();
        assert_eq!(
            url.origin().ascii_serialization(),
            self.issuer.trim_end_matches('/')
        );
        assert_eq!(url.path(), "/authorize");
        let fields: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(fields["response_type"], "code");
        assert_eq!(fields["code_challenge_method"], "S256");
        assert_eq!(fields["client_id"], "archive");
        assert!(!address.contains("invented-client-secret"));
        let callback = Url::parse(&fields["redirect_uri"]).unwrap();
        if changes.get("nonce").is_none() {
            changes["nonce"] = json!(fields["nonce"]);
        }
        let code = uuid::Uuid::new_v4().simple().to_string();
        self.responses.lock().unwrap().insert(
            code.clone(),
            json!({
                "id_token":self.sign(changes),
                "challenge":fields["code_challenge"], "callback":fields["redirect_uri"]
            }),
        );
        format!("{}?code={code}&state={}", callback.path(), fields["state"])
    }

    pub fn sign(&self, changes: Value) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut claims = json!({
            "iss":self.issuer, "sub":"001", "aud":"archive", "iat":now, "exp":now+300,
            "groups":["other"], "preferred_username":"Pat",
            "email":"pat@example.test", "amr":["pwd"]
        });
        for (name, value) in changes.as_object().unwrap() {
            claims[name] = value.clone();
        }
        let encode = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
        let jwt = format!("{}.{}", encode(json!({"alg":"EdDSA"})), encode(claims));
        let signature = self
            .key
            .sign(&CoreJwsSigningAlgorithm::EdDsa, jwt.as_bytes())
            .unwrap();
        format!("{jwt}.{}", URL_SAFE_NO_PAD.encode(signature))
    }
}
