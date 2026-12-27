//! One path of the API with its methods. Each request goes through the same
//! steps here, before and after the code of the endpoint.

use std::pin::Pin;
use std::sync::Arc;

use axum::Json;
use axum::body::Body as Content;
use axum::http::header::{ALLOW, SET_COOKIE, VARY};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::{Action, Kind, Right};
use schemars::{JsonSchema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Value, json};

use super::fields::Description;
use super::filters::Parameter;
use super::request::{ApiRequest, Body, Call, Input};
use super::rest::read_to_its_end;
use super::{Failure, accept, add_versions, options, values};
use crate::authentication;
use crate::texts::Text;

/// The global permission that a request needs. An endpoint cannot leave it out.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code, reason = "paths that are no resource come with later tasks")]
pub enum Permission {
    /// `GET` needs the right to view this kind, `POST` to add, `PUT` and
    /// `PATCH` to change, and `DELETE` to delete.
    ByMethod(Kind),
    /// One right for all methods.
    Always(Right),
    /// The first or the second right, for all methods. A refusal names the
    /// second one.
    Either(Right, Right),
    /// The first right for `GET`, and the second one for all other methods.
    GetOr(Right, Right),
    /// The mark `is_staff` of the account. No right and no superuser stands for it.
    Staff,
    /// Staff, and whoever may watch the system.
    Watching,
    /// Every user who is signed in.
    SignedIn,
}

/// Who sends a request: a user (`Call`) or anybody (`ApiRequest`).
pub trait Caller: Sized + Send + 'static {
    type Permission: Send + Sync + 'static;
    const IS_USER: bool;

    fn identify(request: ApiRequest) -> impl Future<Output = Result<Self, Failure>> + Send;
    fn require(&self, permission: &Self::Permission) -> Result<(), Failure>;
    fn request(&self) -> &ApiRequest;
}

impl Caller for ApiRequest {
    type Permission = ();
    const IS_USER: bool = false;

    /// Nobody needs a credential here. But if there is one, it must be right,
    /// so that a client learns about a wrong token.
    async fn identify(mut request: ApiRequest) -> Result<Self, Failure> {
        let state = Arc::clone(&request.state);
        let actor = authentication::actor(&state, &request.parts, &request.visit).await?;
        request.is_signed_in = actor.is_some();
        Ok(request)
    }

    fn require(&self, (): &()) -> Result<(), Failure> {
        Ok(())
    }

    fn request(&self) -> &ApiRequest {
        self
    }
}

impl Caller for Call {
    type Permission = Permission;
    const IS_USER: bool = true;

    async fn identify(mut request: ApiRequest) -> Result<Self, Failure> {
        let state = Arc::clone(&request.state);
        let actor = authentication::actor(&state, &request.parts, &request.visit).await?;
        let missing = || authentication::missing(&state, &request.parts.headers);
        let actor = actor.ok_or_else(missing)?;
        let actor = actor.at(request.visit.client.address);
        request.is_signed_in = true;
        Ok(Self { actor, request })
    }

    fn require(&self, permission: &Permission) -> Result<(), Failure> {
        let right = match *permission {
            Permission::SignedIn => return Ok(()),
            Permission::Staff => return Ok(self.actor.require_staff()?),
            Permission::Watching if self.actor.is_staff() => return Ok(()),
            Permission::Watching => Right::ViewSystemMonitoring,
            Permission::Either(first, _) if self.actor.may(first) => return Ok(()),
            Permission::Either(_, second) => second,
            Permission::Always(right) => right,
            Permission::GetOr(right, other) => match self.request.parts.method {
                Method::GET | Method::HEAD => right,
                _ => other,
            },
            Permission::ByMethod(kind) => match action(&self.request.parts.method) {
                Some(action) => Right::To(action, kind),
                // The answer is 405.
                None => return Ok(()),
            },
        };
        Ok(self.actor.require(right)?)
    }

    fn request(&self) -> &ApiRequest {
        &self.request
    }
}

/// Looks for the CSRF token in a form of a user who is signed in, if the request has
/// none in a header.
async fn token_of_form(request: &mut ApiRequest, content: Content) -> Result<Content, Failure> {
    let parts = &mut request.parts;
    if !values::is_form(&parts.headers) || !authentication::needs_field(&request.state, parts).await
    {
        return Ok(content);
    }
    let (token, content) = values::form_field(content, authentication::TOKEN_FIELD).await?;
    if let Some(token) = token {
        parts.extensions.insert(authentication::FormToken(token));
    }
    Ok(content)
}

fn action(method: &Method) -> Option<Action> {
    match *method {
        Method::GET | Method::HEAD | Method::OPTIONS => Some(Action::View),
        Method::POST => Some(Action::Add),
        Method::PUT | Method::PATCH => Some(Action::Change),
        Method::DELETE => Some(Action::Delete),
        _ => None,
    }
}

/// The success of a request, with its description for the schema.
pub trait Answer: Send {
    const STATUS: StatusCode;
    const MEDIA_TYPE: &'static str = values::JSON;
    /// Whether 304 can take the place of the content.
    const IS_CONDITIONAL: bool = false;

    /// The schema of the content, or nothing for an answer without content.
    fn schema(schemas: &mut SchemaGenerator) -> Option<Value>;

    fn into_response(self) -> Response;
}

impl<T: Serialize + JsonSchema + Send> Answer for Json<T> {
    const STATUS: StatusCode = StatusCode::OK;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Some(schemas.subschema_for::<T>().to_value())
    }

    fn into_response(self) -> Response {
        IntoResponse::into_response(self)
    }
}

/// 201 with the new object.
pub struct Created<T>(pub T);

impl<T: Serialize + JsonSchema + Send> Answer for Created<T> {
    const STATUS: StatusCode = StatusCode::CREATED;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Json::<T>::schema(schemas)
    }

    fn into_response(self) -> Response {
        (Self::STATUS, Json(self.0)).into_response()
    }
}

/// An answer that sets a cookie too, if there is one.
pub struct WithCookie<T>(pub T, pub Option<HeaderValue>);

impl<T: Answer> Answer for WithCookie<T> {
    const STATUS: StatusCode = T::STATUS;
    const MEDIA_TYPE: &'static str = T::MEDIA_TYPE;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        T::schema(schemas)
    }

    fn into_response(self) -> Response {
        let Self(answer, cookie) = self;
        let mut response = answer.into_response();
        if let Some(cookie) = cookie {
            response.headers_mut().append(SET_COOKIE, cookie);
        }
        response
    }
}

/// 204 after a deletion.
pub struct Deleted;

impl Answer for Deleted {
    const STATUS: StatusCode = StatusCode::NO_CONTENT;

    fn schema(_: &mut SchemaGenerator) -> Option<Value> {
        None
    }

    fn into_response(self) -> Response {
        Self::STATUS.into_response()
    }
}

/// 200 with a content that is not the JSON of the API.
pub struct Other(pub Response);

impl Answer for Other {
    const STATUS: StatusCode = StatusCode::OK;

    fn schema(_: &mut SchemaGenerator) -> Option<Value> {
        None
    }

    fn into_response(self) -> Response {
        self.0
    }
}

type Handled = Pin<Box<dyn Future<Output = Result<Response, Failure>> + Send>>;
type Handler<C> = Box<dyn Fn(C, Content) -> Handled + Send + Sync>;

/// Whether the actor may send a method to one object. It is only for the
/// answer to `OPTIONS`.
pub type MayChange<C> =
    Box<dyn Fn(C) -> Pin<Box<dyn Future<Output = Result<bool, Failure>> + Send>> + Send + Sync>;

struct Operation<C> {
    handler: Handler<C>,
    description: OperationDescription,
}

/// What the schema says about one method of a path.
#[derive(Clone)]
pub(super) struct OperationDescription {
    pub method: Method,
    /// The name of the operation behind the name of the path, such as `list`.
    pub action: &'static str,
    pub parameters: Vec<Parameter>,
    /// The name and the fields of the content that the client sends.
    pub input: Option<(String, Vec<Description>)>,
    /// The media types of this content.
    pub input_types: &'static [&'static str],
    pub status: StatusCode,
    pub media_type: &'static str,
    pub is_conditional: bool,
    pub schema: fn(&mut SchemaGenerator) -> Option<Value>,
}

/// What the schema says about a path.
pub(super) struct EndpointDescription {
    pub path: &'static str,
    pub needs_user: bool,
    pub has_plain_failures: bool,
    pub operations: Vec<OperationDescription>,
}

/// A path of the API below `/api/`. The type of `C` decides who can use it.
pub struct Endpoint<C: Caller> {
    path: &'static str,
    permission: C::Permission,
    formats: &'static [&'static str],
    has_plain_failures: bool,
    operations: Vec<Operation<C>>,
    may_change: Option<MayChange<C>>,
}

impl Endpoint<Call> {
    /// A path for users with this permission, for example `document_types/`.
    pub fn new(path: &'static str, permission: Permission) -> Self {
        Self::with(path, permission)
    }
}

impl Endpoint<ApiRequest> {
    /// A path for everybody, without a credential.
    pub fn open(path: &'static str) -> Self {
        Self::with(path, ())
    }
}

impl<C: Caller> Endpoint<C> {
    fn with(path: &'static str, permission: C::Permission) -> Self {
        Self {
            path,
            permission,
            // A browser that opens a path directly gets the JSON.
            formats: &[values::JSON, "text/html"],
            has_plain_failures: false,
            operations: Vec::new(),
            may_change: None,
        }
    }

    pub(super) fn path(&self) -> &'static str {
        self.path
    }

    /// The media types of an endpoint that does not answer with JSON.
    pub fn formats(mut self, formats: &'static [&'static str]) -> Self {
        self.formats = formats;
        self
    }

    /// Some answers are a [`Failure::Plain`].
    pub(crate) fn plain_failures(mut self) -> Self {
        self.has_plain_failures = true;
        self
    }

    pub fn may_change(mut self, may_change: MayChange<C>) -> Self {
        self.may_change = Some(may_change);
        self
    }

    pub fn get<A: Answer, F>(
        self,
        action: &'static str,
        handler: impl Fn(C) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        self.without_input(Method::GET, action, handler)
    }

    pub fn delete<A: Answer, F>(
        self,
        action: &'static str,
        handler: impl Fn(C) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        self.without_input(Method::DELETE, action, handler)
    }

    pub fn post<I: Input, A: Answer, F>(
        self,
        action: &'static str,
        handler: impl Fn(C, Body<I>) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        self.with_input(Method::POST, action, handler)
    }

    pub fn put<I: Input, A: Answer, F>(
        self,
        action: &'static str,
        handler: impl Fn(C, Body<I>) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        self.with_input(Method::PUT, action, handler)
    }

    pub fn patch<I: Input, A: Answer, F>(
        self,
        action: &'static str,
        handler: impl Fn(C, Body<I>) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        self.with_input(Method::PATCH, action, handler)
    }

    /// Describes the parameters of the last method.
    pub(crate) fn parameters(mut self, parameters: Vec<Parameter>) -> Self {
        if let Some(operation) = self.operations.last_mut() {
            operation.description.parameters = parameters;
        }
        self
    }

    fn without_input<A: Answer, F>(
        self,
        method: Method,
        action: &'static str,
        handler: impl Fn(C) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        let handler = move |caller, _| -> Handled {
            let answer = handler(caller);
            Box::pin(async move { Ok(answer.await?.into_response()) })
        };
        self.operation::<A>(method, action, None, &[], Box::new(handler))
    }

    fn with_input<I: Input, A: Answer, F>(
        self,
        method: Method,
        action: &'static str,
        handler: impl Fn(C, Body<I>) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<A, Failure>> + Send + 'static,
    {
        let is_partial = method == Method::PATCH;
        let handler = move |caller, content| -> Handled {
            let answer = handler(caller, Body::new(content, is_partial));
            Box::pin(async move { Ok(answer.await?.into_response()) })
        };
        let fields = Body::<I>::describe();
        let types: &[_] = if I::IS_JSON_ONLY {
            &[values::JSON]
        } else if fields.iter().any(Description::is_file) {
            &[values::PARTS]
        } else {
            &[values::JSON, values::FORM, values::PARTS]
        };
        let input = Some((I::name(), fields));
        self.operation::<A>(method, action, input, types, Box::new(handler))
    }

    fn operation<A: Answer>(
        mut self,
        method: Method,
        action: &'static str,
        input: Option<(String, Vec<Description>)>,
        input_types: &'static [&'static str],
        handler: Handler<C>,
    ) -> Self {
        self.operations.push(Operation {
            handler,
            description: OperationDescription {
                method,
                action,
                parameters: Vec::new(),
                input,
                input_types,
                status: A::STATUS,
                media_type: A::MEDIA_TYPE,
                is_conditional: A::IS_CONDITIONAL,
                schema: A::schema,
            },
        });
        self
    }

    /// Separates the description, which the schema needs.
    pub(super) fn describe(&self) -> EndpointDescription {
        let operations = self.operations.iter();
        let operations = operations.map(|operation| operation.description.clone());
        EndpointDescription {
            path: self.path,
            needs_user: C::IS_USER,
            has_plain_failures: self.has_plain_failures,
            operations: operations.collect(),
        }
    }

    fn find(&self, method: &Method) -> Option<&Operation<C>> {
        let method = if method == Method::HEAD {
            &Method::GET
        } else {
            method
        };
        let mut operations = self.operations.iter();
        operations.find(|operation| operation.description.method == method)
    }

    fn allowed(&self) -> HeaderValue {
        let order = [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::HEAD,
        ];
        let mut names: Vec<_> = order
            .iter()
            .filter(|method| self.find(method).is_some())
            .map(Method::as_str)
            .collect();
        names.push("OPTIONS");
        HeaderValue::from_str(&names.join(", ")).unwrap_or(HeaderValue::from_static("OPTIONS"))
    }

    /// Answers a request. The order of the checks is a part of the contract,
    /// because the first one that fails is the answer.
    pub(super) async fn answer(&self, mut request: ApiRequest, content: Content) -> Response {
        let content = read_to_its_end(&request.parts.headers, content);
        let accepted = accept::choose(&request.parts.headers, self.formats);
        if let Ok((_, version)) = accepted {
            request.version = version;
        }
        let refused = accepted.err();
        let content = match token_of_form(&mut request, content).await {
            Ok(content) => content,
            Err(failure) => return self.with_methods(failure.into_response()),
        };
        let caller = match (C::identify(request).await, refused) {
            (Ok(caller), None) => caller,
            (Ok(caller), Some(failure)) => {
                return self.finish(Err(failure), caller.request().is_signed_in);
            }
            (Err(_), Some(failure)) | (Err(failure), None) => {
                return self.with_methods(failure.into_response());
            }
        };
        let is_signed_in = caller.request().is_signed_in;
        let connection = caller.request().connection();
        let result = self.run(caller, content).await;
        // A large file may take its time.
        if let Some(connection) = connection
            && is_signed_in
            && result.is_ok()
        {
            connection.keep();
        }
        self.finish(result, is_signed_in)
    }

    async fn run(&self, caller: C, content: Content) -> Result<Response, Failure> {
        caller.require(&self.permission)?;
        let method = caller.request().parts.method.clone();
        if method == Method::OPTIONS {
            return self.options(caller).await;
        }
        let Some(operation) = self.find(&method) else {
            let method = method.to_string();
            let detail = Text::ImpossibleMethod { method };
            return Err(Failure::Refused(StatusCode::METHOD_NOT_ALLOWED, detail));
        };
        if C::IS_USER && !method.is_safe() {
            caller.request().state.requests.place_for_change().await;
        }
        (operation.handler)(caller, content).await
    }

    fn with_methods(&self, mut response: Response) -> Response {
        let headers = response.headers_mut();
        headers.insert(ALLOW, self.allowed());
        headers.append(
            VARY,
            HeaderValue::from_static("Accept, Authorization, Cookie"),
        );
        response
    }

    /// Completes an answer to a caller who may use the path. A stranger does
    /// not learn the versions.
    fn finish(&self, result: Result<Response, Failure>, is_signed_in: bool) -> Response {
        let mut response = self.with_methods(result.unwrap_or_else(Failure::into_response));
        if is_signed_in {
            add_versions(response.headers_mut());
        }
        response
    }

    async fn options(&self, caller: C) -> Result<Response, Failure> {
        let mut actions = serde_json::Map::new();
        for method in [Method::POST, Method::PUT] {
            let Some(operation) = self.find(&method) else {
                continue;
            };
            let description = &operation.description;
            if let Some((_, fields)) = &description.input {
                actions.insert(
                    method.to_string(),
                    options::fields(fields, description.schema),
                );
            }
        }
        let mut inputs = self
            .operations
            .iter()
            .map(|operation| operation.description.input_types);
        let parses = match inputs.any(|types| types == [values::JSON]) {
            true => &[values::JSON][..],
            false => &[values::JSON, values::FORM, values::PARTS],
        };
        let mut answer = json!({
            "name": options::title(self.path),
            "description": "",
            "renders": self.formats,
            "parses": parses,
        });
        // Only fields that the actor can send are of interest.
        let may_change = match &self.may_change {
            Some(may_change) => may_change(caller).await?,
            None => true,
        };
        if may_change && !actions.is_empty() {
            answer["actions"] = actions.into();
        }
        Ok(IntoResponse::into_response(Json(answer)))
    }
}
