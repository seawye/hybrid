use std::io;

use super::Native;
use crate::http::{Body, Config, Http, Method, Request};

impl Http for Native {
    type Client = ureq::Agent;
    type Response = ureq::http::Response<ureq::Body>;
    type Reader = ureq::BodyReader<'static>;

    fn client(config: &Config) -> ureq::Agent {
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(config.timeout)
            .timeout_connect(config.connect)
            .timeout_send_request(config.send)
            .timeout_recv_response(config.response)
            .timeout_recv_body(config.body)
            .timeout_per_read(config.per_read)
            .https_only(config.https_only)
            .http_status_as_error(!config.any_status);
        if let Some(agent) = config.user_agent {
            builder = builder.user_agent(agent);
        }
        builder.build().into()
    }

    fn send(
        client: &ureq::Agent,
        request: &Request<'_>,
        body: Body<'_>,
    ) -> io::Result<Self::Response> {
        fn prepare<B>(
            request: &Request<'_>,
            mut r: ureq::RequestBuilder<B>,
        ) -> ureq::RequestBuilder<B> {
            for (name, value) in &request.headers {
                r = r.header(name, value);
            }
            for (name, value) in &request.query {
                r = r.query(name, value);
            }
            r
        }
        let url = request.url.as_str();
        let sent = match request.method {
            Method::Get => prepare(request, client.get(url)).call(),
            Method::Head => prepare(request, client.head(url)).call(),
            Method::Delete => prepare(request, client.delete(url)).call(),
            Method::Post | Method::Put => {
                let r = prepare(
                    request,
                    if request.method == Method::Post {
                        client.post(url)
                    } else {
                        client.put(url)
                    },
                );
                match body {
                    Body::Empty => r.send_empty(),
                    Body::Bytes(bytes) => r.send(bytes),
                    Body::Reader(reader) => r.send(ureq::SendBody::from_reader(reader)),
                }
            }
        };
        sent.map_err(ureq::Error::into_io)
    }

    fn status(response: &Self::Response) -> u16 {
        response.status().as_u16()
    }

    fn header<'a>(response: &'a Self::Response, name: &str) -> Option<&'a str> {
        response.headers().get(name)?.to_str().ok()
    }

    fn body(response: Self::Response, limit: u64) -> Self::Reader {
        response
            .into_body()
            .into_with_config()
            .limit(limit)
            .reader()
    }
}
