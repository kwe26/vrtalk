//! Where every web request starts. The Android app has its own version of this file, which brings
//! its own list of trusted certificates.

use reqwest::blocking::{Client, ClientBuilder};

pub fn client() -> ClientBuilder {
    Client::builder()
}
