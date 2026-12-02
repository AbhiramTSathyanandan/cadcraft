//! The Craneye API's `GET /v1/auth/whoami`: who the token belongs to and which workspace.

use serde_json::Value;

use crate::config::StageConfig;
use crate::http::{Http, Method, Request, is_unavailable};
use crate::secret::Secret;

/// The signed-in person and their workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoAmI {
    pub user_id: String,
    pub email: String,
    pub tenant_id: String,
    pub tenant_name: String,
    pub role: String,
    /// Only owners are told the plan today.
    pub plan: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum ApiError {
    /// No answer, or a "try later" answer: never a verdict on the account.
    Unreachable,
    /// 401: the token is no longer accepted (expired, or every session was revoked).
    Unauthenticated { code: String },
    /// 403 `member_suspended`.
    Suspended { message: String },
    /// Any other 403, or an account with no workspace.
    Forbidden { message: String },
}

const NO_WORKSPACE: &str = "No active workspace on this account.";
const SUSPENDED: &str = "Your access to this workspace is suspended. Contact the workspace owner.";
const NOT_ALLOWED: &str = "This account cannot use Craneye CAD.";

fn text(v: Option<&Value>, key: &str) -> Option<String> {
    v.and_then(|v| v.get(key)).and_then(Value::as_str).map(str::to_string)
}

/// Asks the API who `access` belongs to.
pub fn whoami(http: &dyn Http, cfg: &StageConfig, access: &Secret) -> Result<WhoAmI, ApiError> {
    let req = Request {
        method: Method::Get,
        url: cfg.api("/v1/auth/whoami"),
        headers: vec![("Authorization".to_string(), Secret::new(format!("Bearer {}", access.expose())))],
        body: None,
    };
    let res = http.send(req).map_err(|_| ApiError::Unreachable)?;
    if is_unavailable(res.status) {
        return Err(ApiError::Unreachable);
    }
    let v: Option<Value> = serde_json::from_str(&res.body).ok();
    let error = v.as_ref().and_then(|v| v.get("error"));
    match res.status {
        200 => {
            let Some(v) = v.as_ref() else { return Err(ApiError::Unreachable) };
            let (user, tenant) = (v.get("user").filter(|u| u.is_object()), v.get("tenant").filter(|t| t.is_object()));
            match (text(user, "id"), text(tenant, "id")) {
                (Some(user_id), Some(tenant_id)) => Ok(WhoAmI {
                    user_id,
                    email: text(user, "email").unwrap_or_default(),
                    tenant_id,
                    tenant_name: text(tenant, "name").unwrap_or_default(),
                    role: text(Some(v), "role").unwrap_or_default(),
                    plan: text(tenant, "plan"),
                }),
                _ => Err(ApiError::Forbidden { message: NO_WORKSPACE.to_string() }),
            }
        }
        401 => Err(ApiError::Unauthenticated { code: text(error, "code").unwrap_or_else(|| "unauthenticated".to_string()) }),
        403 => {
            let message = text(error, "message").filter(|m| !m.trim().is_empty());
            if text(error, "code").as_deref() == Some("member_suspended") {
                Err(ApiError::Suspended { message: message.unwrap_or_else(|| SUSPENDED.to_string()) })
            } else {
                Err(ApiError::Forbidden { message: message.unwrap_or_else(|| NOT_ALLOWED.to_string()) })
            }
        }
        // Anything else (a 404 from a proxy, a 400) says nothing about the account.
        _ => Err(ApiError::Unreachable),
    }
}
