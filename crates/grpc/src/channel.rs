//! A tower service over an HTTP/2 connection of `sendrook-http`.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use http::uri::{Authority, PathAndQuery, Scheme, Uri};
use http::{HeaderMap, HeaderName, HeaderValue};
use hyper::body::Incoming;
use hyper::client::conn::http2::SendRequest;
use sendrook_http::H2Conn;
use tonic::body::Body;
use tonic::metadata::MetadataMap;
use url::Url;

use crate::error::GrpcError;

/// Sends requests on one HTTP/2 connection; clones share the connection. Requests with a
/// bare path (as tonic clients build them) get the connection's scheme and authority.
#[derive(Clone)]
pub struct Channel {
    sender: SendRequest<Body>,
    origin: Url,
    scheme: Scheme,
    authority: Authority,
}

impl Channel {
    pub fn new(conn: H2Conn<Body>) -> Channel {
        let origin = conn.origin;
        let scheme = match origin.scheme() {
            "https" => Scheme::HTTPS,
            _ => Scheme::HTTP,
        };
        let host = origin.host_str().unwrap_or_default();
        let authority = match origin.port_or_known_default() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        };
        Channel {
            sender: conn.sender,
            scheme,
            authority: authority
                .parse()
                .expect("connection origin has a valid authority"),
            origin,
        }
    }

    /// `http(s)://host:port/` of the connection.
    pub fn origin(&self) -> &Url {
        &self.origin
    }
}

impl tower::Service<http::Request<Body>> for Channel {
    type Response = http::Response<Incoming>;
    type Error = hyper::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.sender.poll_ready(cx)
    }

    fn call(&mut self, mut req: http::Request<Body>) -> Self::Future {
        if req.uri().scheme().is_none() {
            let mut parts = std::mem::take(req.uri_mut()).into_parts();
            parts.scheme = Some(self.scheme.clone());
            parts.authority = Some(self.authority.clone());
            parts
                .path_and_query
                .get_or_insert(PathAndQuery::from_static("/"));
            *req.uri_mut() = Uri::from_parts(parts).expect("origin plus path is a valid URI");
        }
        Box::pin(self.sender.send_request(req))
    }
}

/// Request headers from metadata pairs (names lowercased, order kept); `-bin` values
/// must be base64.
pub(crate) fn metadata(pairs: &[(String, String)]) -> Result<HeaderMap, GrpcError> {
    let mut headers = HeaderMap::with_capacity(pairs.len());
    for (name, value) in pairs {
        let invalid = || GrpcError::MetadataInvalid { name: name.clone() };
        let key =
            HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes()).map_err(|_| invalid())?;
        let value = HeaderValue::from_str(value).map_err(|_| invalid())?;
        if key.as_str().ends_with("-bin") {
            let mut single = HeaderMap::with_capacity(1);
            single.insert(key.clone(), value.clone());
            let decodes = MetadataMap::from_headers(single)
                .get_bin(key.as_str())
                .is_some_and(|v| v.to_bytes().is_ok());
            if !decodes {
                return Err(invalid());
            }
        }
        headers.append(key, value);
    }
    Ok(headers)
}

#[cfg(test)]
#[path = "channel/tests.rs"]
mod tests;
