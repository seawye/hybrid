//! HTTP requests: the session server, update and plugin downloads, the Vanilla data, remote
//! backups. Blocking: callers run them on a thread of their own or a blocking task.
//!
//! The API is the small part of an HTTP client the core needs, so a target brings its own
//! client (native: `ureq` with rustls; the browser: `fetch`). A target without one fails every
//! request with [`io::ErrorKind::Unsupported`].

use std::io::{self, Read};
use std::time::Duration;

use crate::Current;

/// The HTTP client of a backend.
pub trait Http {
    /// A client: its settings and pooled connections.
    type Client: Send + Sync;
    /// An answer whose body is not read yet.
    type Response;
    /// The body of an answer, read as it arrives.
    type Reader: Read + Send;
    /// A client with `config`.
    fn client(config: &Config) -> Self::Client;
    /// Sends `request` with `body`; waits for the head of the answer.
    fn send(
        client: &Self::Client,
        request: &Request<'_>,
        body: Body<'_>,
    ) -> io::Result<Self::Response>;
    /// The status code of `response`.
    fn status(response: &Self::Response) -> u16;
    /// The value of the header `name` of `response`, if it is text.
    fn header<'a>(response: &'a Self::Response, name: &str) -> Option<&'a str>;
    /// The body of `response`; reading more than `limit` bytes fails.
    fn body(response: Self::Response, limit: u64) -> Self::Reader;
}

/// The settings of a [`Client`]. A timeout of `None` does not apply.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// The whole request, body included.
    pub timeout: Option<Duration>,
    /// Opening the connection (TLS included).
    pub connect: Option<Duration>,
    /// Sending the request.
    pub send: Option<Duration>,
    /// Waiting for the head of the answer.
    pub response: Option<Duration>,
    /// Receiving the whole body.
    pub body: Option<Duration>,
    /// Each read of the body.
    pub per_read: Option<Duration>,
    /// Refuse plain `http` addresses.
    pub https_only: bool,
    /// The `User-Agent` header.
    pub user_agent: Option<&'static str>,
    /// Hand every answer to the caller: without it, an answer with an error status (4xx, 5xx)
    /// is an error.
    pub any_status: bool,
}

/// The method of a [`Request`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Delete,
}

/// What a [`Request`] sends.
pub enum Body<'a> {
    /// Nothing.
    Empty,
    /// These bytes.
    Bytes(&'a [u8]),
    /// What this reader gives (with a `Content-Length` header, if the caller set one; chunked
    /// otherwise).
    Reader(&'a mut (dyn Read + Send)),
}

impl std::fmt::Debug for Body<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Bytes(b) => write!(f, "Bytes({})", b.len()),
            Self::Reader(_) => f.write_str("Reader"),
        }
    }
}

/// An HTTP client: settings and pooled connections. Cheap to share.
pub struct Client(<Current as Http>::Client);

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    /// A client with `config`.
    pub fn new(config: &Config) -> Self {
        Self(<Current as Http>::client(config))
    }

    /// A request of `method` to `url`.
    pub fn request(&self, method: Method, url: impl Into<String>) -> Request<'_> {
        Request {
            client: self,
            method,
            url: url.into(),
            headers: Vec::new(),
            query: Vec::new(),
        }
    }

    /// A `GET` request to `url`.
    pub fn get(&self, url: impl Into<String>) -> Request<'_> {
        self.request(Method::Get, url)
    }

    /// A `HEAD` request to `url`.
    pub fn head(&self, url: impl Into<String>) -> Request<'_> {
        self.request(Method::Head, url)
    }

    /// A `POST` request to `url`.
    pub fn post(&self, url: impl Into<String>) -> Request<'_> {
        self.request(Method::Post, url)
    }

    /// A `PUT` request to `url`.
    pub fn put(&self, url: impl Into<String>) -> Request<'_> {
        self.request(Method::Put, url)
    }

    /// A `DELETE` request to `url`.
    pub fn delete(&self, url: impl Into<String>) -> Request<'_> {
        self.request(Method::Delete, url)
    }
}

/// A request being built.
#[derive(Debug)]
pub struct Request<'a> {
    client: &'a Client,
    /// The method.
    pub method: Method,
    /// The address, without the query parameters of [`Request::query`].
    pub url: String,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The query parameters, not yet encoded.
    pub query: Vec<(String, String)>,
}

impl Request<'_> {
    /// Adds the header `name: value`.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Adds the query parameter `name=value` (encoded when sent).
    #[must_use]
    pub fn query(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((name.into(), value.into()));
        self
    }

    /// Sends the request without a body; waits for the head of the answer.
    pub fn call(self) -> io::Result<Response> {
        self.send(Body::Empty)
    }

    /// Sends the request with `body`; waits for the head of the answer.
    pub fn send(self, body: Body<'_>) -> io::Result<Response> {
        <Current as Http>::send(&self.client.0, &self, body).map(Response)
    }
}

/// An answer whose body is not read yet.
pub struct Response(<Current as Http>::Response);

impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status())
            .finish_non_exhaustive()
    }
}

impl Response {
    /// The status code.
    pub fn status(&self) -> u16 {
        <Current as Http>::status(&self.0)
    }

    /// The value of the header `name` (any case), if it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        <Current as Http>::header(&self.0, name)
    }

    /// The body, read as it arrives; reading more than `limit` bytes fails.
    pub fn into_reader(self, limit: u64) -> <Current as Http>::Reader {
        <Current as Http>::body(self.0, limit)
    }

    /// The body as bytes; more than `limit` bytes fail.
    pub fn read_to_vec(self, limit: u64) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        self.into_reader(limit).read_to_end(&mut out)?;
        Ok(out)
    }

    /// The body as text, bytes other than UTF-8 replaced; more than `limit` bytes fail.
    pub fn read_to_string(self, limit: u64) -> io::Result<String> {
        let bytes = self.read_to_vec(limit)?;
        Ok(String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }
}
