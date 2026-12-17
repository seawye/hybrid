use std::io;

use super::Wasi;
use crate::http::{Body, Config, Http, Request};

/// Without the browser's host, WASI preview 1 opens no connections: no answer exists.
#[cfg(not(feature = "browser"))]
#[derive(Debug)]
pub enum NoResponse {}

/// Without the browser's host, a client has nothing to hold.
#[cfg(not(feature = "browser"))]
#[derive(Debug)]
pub struct NoClient;

#[cfg(not(feature = "browser"))]
impl Http for Wasi {
    type Client = NoClient;
    type Response = NoResponse;
    type Reader = io::Empty;

    fn client(_config: &Config) -> NoClient {
        NoClient
    }

    fn send(_client: &NoClient, _request: &Request<'_>, _body: Body<'_>) -> io::Result<NoResponse> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn status(response: &NoResponse) -> u16 {
        match *response {}
    }

    fn header<'a>(response: &'a NoResponse, _name: &str) -> Option<&'a str> {
        match *response {}
    }

    fn body(response: NoResponse, _limit: u64) -> io::Empty {
        match response {}
    }
}

#[cfg(feature = "browser")]
use super::browser;

#[cfg(feature = "browser")]
impl Http for Wasi {
    type Client = browser::Client;
    type Response = browser::Response;
    type Reader = browser::Limited;

    fn client(config: &Config) -> browser::Client {
        browser::client(config)
    }

    fn send(
        client: &browser::Client,
        request: &Request<'_>,
        body: Body<'_>,
    ) -> io::Result<browser::Response> {
        browser::send(client, request, body)
    }

    fn status(response: &browser::Response) -> u16 {
        browser::status(response)
    }

    fn header<'a>(response: &'a browser::Response, name: &str) -> Option<&'a str> {
        browser::header(response, name)
    }

    fn body(response: browser::Response, limit: u64) -> browser::Limited {
        browser::body(response, limit)
    }
}
