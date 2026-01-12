use crate::api::error::EpicAPIError;
use crate::api::types::download_manifest::DownloadManifest;
use crate::api::types::fab_asset_manifest::DownloadInfo;
use crate::api::types::fab_library::FabLibrary;
use crate::api::EpicAPI;
use log::{debug, error, warn};
use reqwest::cookie::CookieStore;
use std::borrow::BorrowMut;
use std::str::FromStr;
use url::Url;

impl EpicAPI {
    pub async fn fab_asset_manifest(
        &self,
        artifact_id: &str,
        namespace: &str,
        asset_id: &str,
        platform: Option<&str>,
    ) -> Result<Vec<DownloadInfo>, EpicAPIError> {
        let url = format!("https://www.fab.com/e/artifacts/{}/manifest", artifact_id);
        let parsed_url = Url::parse(&url).unwrap();

        // Check if we have a CSRF cookie
        let has_csrf = self
            .cookie_jar
            .cookies(&parsed_url)
            .map(|vals| {
                let s = vals.to_str().unwrap_or("");
                s.contains("XSRF-TOKEN") || s.contains("csrftoken")
            })
            .unwrap_or(false);

        // Warm-up if missing
        if !has_csrf {
            println!(
                "test_debug: Missing CSRF cookie. Forcing warm-up via GET https://www.fab.com"
            );
            let _ = self
                .authorized_get_client(Url::parse("https://www.fab.com").unwrap())
                .send()
                .await;
        }

        // Debug: Check cookies
        if let Some(cookies) = self.cookie_jar.cookies(&parsed_url) {
            println!("test_debug: Cookies for {}: {:?}", url, cookies.to_str());
        } else {
            println!("test_debug: No cookies for {}", url);
        }

        let mut rb = self.authorized_post_client(parsed_url.clone());

        // Try to inject CSRF token if present
        if let Some(cookies_val) = self.cookie_jar.cookies(&parsed_url) {
            if let Ok(cookies_str) = cookies_val.to_str() {
                for cookie in cookies_str.split(';') {
                    let parts: Vec<&str> = cookie.trim().split('=').collect();
                    if parts.len() == 2 {
                        let name = parts[0];
                        let value = parts[1];
                        if name == "XSRF-TOKEN" {
                            println!("test_debug: Found XSRF-TOKEN, adding header X-XSRF-TOKEN");
                            // decode if needed (value might be raw or encoded, simple replace for % if basic)
                            // or just send as is for now as urlencoding is not avail
                            let decoded = value
                                .replace("%3D", "=")
                                .replace("%2F", "/")
                                .replace("%2B", "+");
                            rb = rb.header("X-XSRF-TOKEN", decoded);
                        } else if name == "csrftoken" {
                            println!("test_debug: Found csrftoken, adding header X-CSRFToken");
                            rb = rb.header("X-CSRFToken", value);
                        }
                    }
                }
            }
        }

        match rb
            .json(&serde_json::json!({
                "item_id": asset_id,
                "namespace": namespace,
                "platform": platform.unwrap_or("Windows"),
            }))
            .send()
            .await
        {
            Ok(response) => {
                if response.status() == reqwest::StatusCode::OK {
                    let text = response.text().await.unwrap();
                    match serde_json::from_str::<
                        crate::api::types::fab_asset_manifest::FabAssetManifest,
                    >(&text)
                    {
                        Ok(manifest) => Ok(manifest.download_info),
                        Err(e) => {
                            error!("{:?}", e);
                            debug!("{}", text);
                            Err(EpicAPIError::Unknown)
                        }
                    }
                } else if response.status() == reqwest::StatusCode::FORBIDDEN {
                    Err(EpicAPIError::FabTimeout)
                } else {
                    debug!("{:?}", response.headers());
                    warn!(
                        "{} result: {}",
                        response.status(),
                        response.text().await.unwrap()
                    );
                    Err(EpicAPIError::Unknown)
                }
            }
            Err(e) => {
                error!("{:?}", e);
                Err(EpicAPIError::Unknown)
            }
        }
    }

    pub async fn fab_download_manifest(
        &self,
        download_info: DownloadInfo,
        distribution_point_url: &str,
    ) -> Result<DownloadManifest, EpicAPIError> {
        match download_info.get_distribution_point_by_base_url(distribution_point_url) {
            None => {
                error!("Distribution point not found");
                Err(EpicAPIError::Unknown)
            }
            Some(point) => {
                if point.signature_expiration < time::OffsetDateTime::now_utc() {
                    error!("Expired signature");
                    Err(EpicAPIError::Unknown)
                } else {
                    let client = EpicAPI::build_client(self.cookie_jar.clone())
                        .build()
                        .unwrap();
                    match client
                        .get(Url::from_str(&point.manifest_url).unwrap())
                        .send()
                        .await
                    {
                        Ok(response) => {
                            if response.status() == reqwest::StatusCode::OK {
                                match response.bytes().await {
                                    Ok(data) => match DownloadManifest::parse(data.to_vec()) {
                                        None => {
                                            error!("Unable to parse the Download Manifest");
                                            Err(EpicAPIError::Unknown)
                                        }
                                        Some(man) => Ok(man),
                                    },
                                    Err(_) => Err(EpicAPIError::Unknown),
                                }
                            } else {
                                warn!(
                                    "{} result: {}",
                                    response.status(),
                                    response.text().await.unwrap()
                                );
                                Err(EpicAPIError::Unknown)
                            }
                        }
                        Err(_) => Err(EpicAPIError::Unknown),
                    }
                }
            }
        }
    }

    pub async fn fab_library_items(
        &mut self,
        account_id: String,
    ) -> Result<FabLibrary, EpicAPIError> {
        let mut library = FabLibrary::default();

        loop {
            let url = match &library.cursors.next {
                None => {
                    format!(
                        "https://www.fab.com/e/accounts/{}/ue/library?count=100",
                        account_id
                    )
                }
                Some(c) => {
                    format!(
                        "https://www.fab.com/e/accounts/{}/ue/library?cursor={}&count=100",
                        account_id, c
                    )
                }
            };

            match self
                .authorized_get_client(Url::parse(&url).unwrap())
                .send()
                .await
            {
                Ok(response) => {
                    if response.status() == reqwest::StatusCode::OK {
                        let text = response.text().await.unwrap();
                        match serde_json::from_str::<FabLibrary>(&text) {
                            Ok(mut api_library) => {
                                library.cursors.next = api_library.cursors.next;
                                library.results.append(api_library.results.borrow_mut());
                            }
                            Err(e) => {
                                error!("{:?}", e);
                                debug!("{}", text);
                                library.cursors.next = None;
                            }
                        }
                    } else {
                        debug!("{:?}", response.headers());
                        warn!(
                            "{} result: {}",
                            response.status(),
                            response.text().await.unwrap()
                        );
                    }
                }
                Err(e) => {
                    error!("{:?}", e);
                    library.cursors.next = None;
                }
            }
            if library.cursors.next.is_none() {
                break;
            }
        }

        Ok(library)
    }
}
