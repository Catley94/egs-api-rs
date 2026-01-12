use reqwest::header::HeaderMap;
use reqwest::{Client, ClientBuilder, RequestBuilder};
use types::account::UserData;
use url::Url;

/// Module holding the API types
pub mod types;

/// Various API Utils
pub mod utils;

/// Error type
pub mod error;

/// Fab Methods
pub mod fab;

///Account methods
pub mod account;

/// EGS Methods
pub mod egs;
/// Session Handling
pub mod login;

use reqwest::cookie::Jar;
use std::sync::Arc;

#[derive(Default, Debug, Clone)]
pub(crate) struct EpicAPI {
    client: Client,
    pub(crate) user_data: UserData,
    pub(crate) cookie_jar: Arc<Jar>,
}

impl EpicAPI {
    pub fn new() -> Self {
        let cookie_jar = Arc::new(Jar::default());
        let client = EpicAPI::build_client(cookie_jar.clone()).build().unwrap();
        EpicAPI {
            client,
            user_data: Default::default(),
            cookie_jar,
        }
    }

    fn build_client(cookie_jar: Arc<Jar>) -> ClientBuilder {
        let mut headers = HeaderMap::new();
        headers.insert(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36".parse().unwrap(),
        );
        headers.insert("Origin", "https://www.fab.com".parse().unwrap());
        headers.insert("Referer", "https://www.fab.com/".parse().unwrap());
        headers.insert("Sec-Fetch-Dest", "empty".parse().unwrap());
        headers.insert("Sec-Fetch-Mode", "cors".parse().unwrap());
        headers.insert("Sec-Fetch-Site", "same-origin".parse().unwrap());
        // Remove Correlation ID as it might flag us as automation
        // headers.insert(
        //     "X-Epic-Correlation-ID",
        //     "UE4-c176f7154c2cda1061cc43ab52598e2b-93AFB486488A22FDF70486BD1D883628-BFCD88F649E997BA203FF69F07CE578C".parse().unwrap()
        // );
        reqwest::Client::builder()
            .default_headers(headers)
            .cookie_provider(cookie_jar)
    }

    fn authorized_get_client(&self, url: Url) -> RequestBuilder {
        self.set_authorization_header(self.client.get(url))
    }

    fn authorized_post_client(&self, url: Url) -> RequestBuilder {
        self.set_authorization_header(self.client.post(url))
    }

    fn set_authorization_header(&self, rb: RequestBuilder) -> RequestBuilder {
        rb.header(
            "Authorization",
            format!(
                "{} {}",
                self.user_data
                    .token_type
                    .as_ref()
                    .unwrap_or(&"bearer".to_string()),
                self.user_data
                    .access_token
                    .as_ref()
                    .unwrap_or(&"".to_string())
            ),
        )
    }
}
