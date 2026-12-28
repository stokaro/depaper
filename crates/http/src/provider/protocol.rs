//! OpenID Connect authorization code flow. The provider chooses the
//! subject. A display name or an email address cannot identify an account.

use std::collections::BTreeMap;
use std::time::Duration;

use depaper_config::{Provider, SignIn, TokenAuth};
use depaper_core::ProviderIdentity;
use openidconnect::core::{
    CoreAuthDisplay, CoreAuthPrompt, CoreAuthenticationFlow, CoreClientAuthMethod,
    CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey, CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm, CoreProviderMetadata, CoreRevocableToken, CoreRevocationErrorResponse,
    CoreTokenIntrospectionResponse, CoreTokenType,
};
use openidconnect::{
    AccessToken, AccessTokenHash, AdditionalClaims, AuthType, AuthorizationCode, Client, ClientId,
    ClientSecret, CsrfToken, EmptyExtraTokenFields, EndpointMaybeSet, EndpointNotSet, EndpointSet,
    HttpRequest, HttpResponse, IdToken, IdTokenFields, IssuerUrl, Nonce, NonceVerifier,
    OAuth2TokenResponse, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse, UserInfoClaims,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// A provider can give the group list a name of its own.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Extra(BTreeMap<String, Value>);

impl AdditionalClaims for Extra {}

type Identity =
    IdToken<Extra, CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm>;
type Fields = IdTokenFields<
    Extra,
    EmptyExtraTokenFields,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;
type Service = Client<
    Extra,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    StandardTokenResponse<Fields, CoreTokenType>,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

// Keep provider responses, addresses, tokens and errors out of the log.
type Failure = &'static str;

pub(crate) struct Connection {
    issuer: String,
    service: Service,
    client: reqwest::Client,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Proof {
    issuer: String,
    nonce: String,
    verifier: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Person {
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub groups: Vec<String>,
    satisfies_mfa: bool,
}

impl Person {
    pub fn identity<'a>(&'a self, provider: &'a Provider) -> ProviderIdentity<'a> {
        ProviderIdentity {
            provider: &provider.id,
            subject: &self.subject,
            name: self.name.as_deref(),
            groups: &self.groups,
            satisfies_mfa: self.satisfies_mfa,
        }
    }
}

async fn send(client: reqwest::Client, request: HttpRequest) -> std::io::Result<HttpResponse> {
    let request = reqwest::Request::try_from(request).map_err(std::io::Error::other)?;
    let mut response = client
        .execute(request)
        .await
        .map_err(std::io::Error::other)?;
    let mut answer = openidconnect::http::Response::builder().status(response.status());
    if let Some(headers) = answer.headers_mut() {
        *headers = response.headers().clone();
    }
    let mut body = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(std::io::Error::other)? {
        if body.len().saturating_add(bytes.len()) > 1024 * 1024 {
            return Err(std::io::Error::other("provider response exceeds 1 MiB"));
        }
        body.extend_from_slice(&bytes);
    }
    answer.body(body).map_err(std::io::Error::other)
}

impl Connection {
    pub async fn discover(provider: &Provider, callback: &str) -> Result<Self, Failure> {
        Self::connect(provider, Some(callback)).await
    }

    async fn connect(provider: &Provider, callback: Option<&str>) -> Result<Self, Failure> {
        let issuer = IssuerUrl::new(provider.issuer.clone()).map_err(|_| "invalid issuer")?;
        let secure = issuer.url().scheme() == "https";
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(secure)
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| "cannot prepare provider request")?;
        let http = |request| send(client.clone(), request);
        // The two issuer names share a discovery URL. Only a setting that
        // names the document itself leaves the final slash unspecified.
        let metadata = match CoreProviderMetadata::discover_async(issuer, &http).await {
            Err(openidconnect::DiscoveryError::Validation(_))
                if provider.discovery_address && !provider.issuer.ends_with('/') =>
            {
                let alternate = IssuerUrl::new(format!("{}/", provider.issuer))
                    .map_err(|_| "invalid issuer")?;
                CoreProviderMetadata::discover_async(alternate, &http).await
            }
            other => other,
        }
        .map_err(|_| "provider discovery failed")?;
        let issuer = metadata.issuer().as_str().to_owned();
        let scheme = metadata.authorization_endpoint().url().scheme();
        if !(scheme == "https" || scheme == "http" && !secure) {
            return Err("unsupported authorization address");
        }
        let methods = metadata.token_endpoint_auth_methods_supported();
        let post = methods.is_some_and(|methods| {
            methods.contains(&CoreClientAuthMethod::ClientSecretPost)
                && !methods.contains(&CoreClientAuthMethod::ClientSecretBasic)
        });
        let auth = match provider.authentication {
            Some(TokenAuth::Post) => AuthType::RequestBody,
            None if post => AuthType::RequestBody,
            _ => AuthType::BasicAuth,
        };
        let secret = callback
            .filter(|_| !provider.secret.expose().is_empty())
            .map(|_| ClientSecret::new(provider.secret.expose().to_owned()));
        let mut service = Service::from_provider_metadata(
            metadata,
            ClientId::new(provider.client_id.clone()),
            secret,
        )
        .set_auth_type(auth);
        if let Some(callback) = callback {
            let callback =
                RedirectUrl::new(callback.to_owned()).map_err(|_| "invalid return address")?;
            service = service.set_redirect_uri(callback);
        }
        Ok(Self {
            issuer,
            service,
            client,
        })
    }

    pub fn start(&self, provider: &Provider) -> (String, String, Proof) {
        let mut visit = self.service.authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        );
        for name in &provider.scopes {
            if name != "openid" {
                visit = visit.add_scope(Scope::new(name.clone()));
            }
        }
        let verifier = if provider.pkce {
            let (challenge, key) = PkceCodeChallenge::new_random_sha256();
            visit = visit.set_pkce_challenge(challenge);
            Some(key.secret().clone())
        } else {
            None
        };
        let (url, state, nonce) = visit.url();
        (
            url.into(),
            state.secret().clone(),
            Proof {
                issuer: self.issuer.clone(),
                nonce: nonce.secret().clone(),
                verifier,
            },
        )
    }

    pub async fn finish(
        &self,
        settings: &SignIn,
        provider: &Provider,
        code: &str,
        proof: Proof,
    ) -> Result<Person, Failure> {
        if proof.issuer != self.issuer {
            return Err("provider issuer changed");
        }
        let request = |request| send(self.client.clone(), request);
        let mut exchange = self
            .service
            .exchange_code(AuthorizationCode::new(code.to_owned()))
            .map_err(|_| "provider has no token endpoint")?;
        if let Some(value) = proof.verifier {
            exchange = exchange.set_pkce_verifier(PkceCodeVerifier::new(value));
        }
        let tokens = exchange
            .request_async(&request)
            .await
            .map_err(|_| "provider refused the code")?;
        let token = tokens
            .id_token()
            .ok_or("provider did not send an ID token")?;
        self.verify(
            settings,
            provider,
            token,
            Some(tokens.access_token()),
            &Nonce::new(proof.nonce),
        )
        .await
    }

    /// The app has its own registered callback. It exchanges its code
    /// directly and must not submit an ID token bound to a browser visit.
    pub async fn from_app(
        settings: &SignIn,
        provider: &Provider,
        encoded: &str,
        access: Option<&str>,
    ) -> Result<Person, Failure> {
        let token = encoded
            .parse::<Identity>()
            .map_err(|_| "invalid ID token")?;
        let access = access.map(|s| AccessToken::new(s.to_owned()));
        let service = Self::connect(provider, None).await?;
        service
            .verify(
                settings,
                provider,
                &token,
                access.as_ref(),
                |nonce: Option<&Nonce>| {
                    if nonce.is_some() {
                        return Err("this visit requires a nonce".into());
                    }
                    Ok(())
                },
            )
            .await
    }

    async fn verify(
        &self,
        settings: &SignIn,
        provider: &Provider,
        token: &Identity,
        access: Option<&AccessToken>,
        nonce: impl NonceVerifier,
    ) -> Result<Person, Failure> {
        let request = |request| send(self.client.clone(), request);
        let check = self.service.id_token_verifier();
        let claims = token
            .claims(&check, nonce)
            .map_err(|_| "invalid ID token")?;
        if claims
            .authorized_party()
            .is_some_and(|party| party != self.service.client_id())
        {
            return Err("wrong authorized party");
        }
        if let Some(expected) = claims.access_token_hash() {
            let actual = AccessTokenHash::from_token(
                access.ok_or("no access token")?,
                token.signing_alg().map_err(|_| "invalid signing method")?,
                token
                    .signing_key(&check)
                    .map_err(|_| "invalid signing key")?,
            )
            .map_err(|_| "cannot verify access token")?;
            if &actual != expected {
                return Err("invalid access token");
            }
        }
        let subject = claims.subject();
        if subject.is_empty() || subject.chars().nth(191).is_some() || subject.contains('\0') {
            return Err("invalid subject");
        }
        let satisfies_mfa = claims.auth_method_refs().is_some_and(|methods| {
            methods.iter().any(|method| {
                settings
                    .trusted_methods
                    .iter()
                    .any(|trusted| trusted == method.as_str())
            })
        });
        let info: Option<UserInfoClaims<Extra, CoreGenderClaim>> = if provider.fetch_userinfo
            && self.service.user_info_url().is_some()
            && let Some(access) = access
        {
            // A public client can present just the signed identity. A
            // browser code exchange always supplies the access token.
            let read = self
                .service
                .user_info(access.clone(), Some(subject.clone()))
                .map_err(|_| "invalid user information endpoint")?;
            Some(
                read.request_async(&request)
                    .await
                    .map_err(|_| "invalid user information")?,
            )
        } else {
            None
        };
        let user = info
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "invalid user information")?;
        let signed = serde_json::to_value(claims).map_err(|_| "invalid ID token claims")?;
        let field = |key: &str| {
            user.as_ref()
                .and_then(|u| u.get(key))
                .or_else(|| signed.get(key))
        };
        let text = |key| field(key).and_then(Value::as_str).map(str::to_owned);
        let groups = match field(&settings.group_claim) {
            Some(Value::String(name)) => vec![name.clone()],
            Some(Value::Array(names)) => names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        Ok(Person {
            subject: subject.as_str().to_owned(),
            name: text("preferred_username").or_else(|| text("name")),
            email: text("email"),
            groups,
            satisfies_mfa,
        })
    }
}
