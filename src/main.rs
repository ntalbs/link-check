use clap::Parser;
use reqwest::{
    Client, ClientBuilder,
    header::{self, HeaderMap, HeaderValue},
};
use scraper::{Html, Selector};
use std::{
    collections::{HashSet, VecDeque},
    io::{Write, stdout},
    time::Duration,
};
use url::{ParseError, Url};

#[derive(Debug, Parser)]
#[clap(version)]
struct Argument {
    start_url: String,
}

struct Link {
    url: String,
    from: Option<String>,
    result: Option<Box<dyn std::error::Error>>,
}

struct CrawlState {
    client: Client,
    start_url: Url,
    visited: HashSet<String>,
    queue: VecDeque<Link>,
    invalid: Vec<Link>,
}

const TIMEOUT_SECS: u64 = 5;

impl CrawlState {
    fn new(start_url: String) -> Self {
        let mut default_headers = HeaderMap::new();
        default_headers.insert(
            header::USER_AGENT,
            HeaderValue::from_static("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        );
        default_headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
        );
        default_headers.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("en-GB,en;q=0.9,ko;q=0.8"),
        );
        default_headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("UTF-8"));

        let mut crawl_state = CrawlState {
            client: ClientBuilder::new()
                .default_headers(default_headers)
                .timeout(Duration::from_secs(TIMEOUT_SECS))
                .build()
                .unwrap(),
            start_url: Url::parse(&start_url).unwrap(),
            visited: HashSet::new(),
            queue: VecDeque::new(),
            invalid: Vec::new(),
        };
        crawl_state.enqueue(Link {
            url: start_url.clone(),
            from: None,
            result: None,
        });
        crawl_state
    }

    fn enqueue(&mut self, link: Link) {
        if self.visited.insert(link.url.clone()) {
            self.queue.push_back(link);
        }
    }

    fn next_url(&mut self) -> Option<Link> {
        self.queue.pop_front()
    }

    fn add_invalid(&mut self, link: Link) {
        self.invalid.push(link);
    }

    fn is_internal(&self, url: &Url) -> bool {
        self.start_url.domain() == url.domain()
    }

    async fn get_html(&self, url: &Url) -> Result<String, Box<dyn std::error::Error>> {
        let html = self
            .client
            .get(url.as_str())
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        Ok(html)
    }

    async fn links_from(&self, url: &Url) -> Result<Vec<Link>, Box<dyn std::error::Error>> {
        let a = Selector::parse("a").unwrap();

        let html = self.get_html(url).await?;

        Ok(Html::parse_document(&html)
            .select(&a)
            .map(|a| a.attr("href").unwrap_or_default())
            .filter(|u| !u.is_empty())
            .map(|u| Link {
                url: u.to_string(),
                from: Some(url.to_string()),
                result: None,
            })
            .collect::<Vec<Link>>())
    }
}

fn to_url(url: &str, from: &Option<String>) -> Result<Url, ParseError> {
    let mut url = if url.starts_with("http://") || url.starts_with("https://") {
        Url::parse(url)?
    } else {
        Url::parse(from.as_ref().unwrap())?.join(url)?
    };

    url.set_fragment(None);
    Ok(url)
}

async fn run(start_url: String) -> Result<CrawlState, Box<dyn std::error::Error>> {
    let mut crawl_state = CrawlState::new(start_url);

    while let Some(link) = crawl_state.next_url() {
        print!(
            "\r\x1b[K>>> checking: visited: {}, queue: {}, {}",
            crawl_state.visited.len(),
            crawl_state.queue.len(),
            link.url
        );
        stdout().flush().unwrap();

        let url = match to_url(&link.url, &link.from) {
            Ok(url) => url,
            Err(_) => {
                crawl_state.add_invalid(link);
                continue;
            }
        };

        if crawl_state.is_internal(&url) {
            match crawl_state.links_from(&url).await {
                Ok(links) => {
                    for ln in links {
                        crawl_state.enqueue(ln);
                    }
                }
                Err(_) => crawl_state.add_invalid(link),
            }
        } else {
            match crawl_state.get_html(&url).await {
                Ok(_) => {
                    // valid: do nothing
                }
                Err(e) => {
                    let mut link = link;
                    link.result = Some(e);
                    crawl_state.add_invalid(link)
                }
            }
        }
    }

    Ok(crawl_state)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = Argument::parse();
    let crawl_state = run(arg.start_url).await?;

    println!();

    for broken_link in crawl_state.invalid {
        println!("{}", broken_link.url);
        println!("\tfrom {}", broken_link.from.unwrap());
        println!("\terror: {}", broken_link.result.unwrap());
    }

    Ok(())
}
