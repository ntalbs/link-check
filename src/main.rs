use reqwest::{Client, ClientBuilder};
use scraper::{Html, Selector};
use std::{
    collections::{HashSet, VecDeque},
    io::{Write, stdout},
    time::Duration,
};
use url::{ParseError, Url};
use clap::Parser;

#[derive(Debug, Parser)]
#[clap(version)]
struct Argument {
    start_url: String,
}

struct InvalidUrl {
    page_url: String,
    invalid_url: String,
}

struct CrawlState {
    client: Client,
    base_url: Url,
    visited: HashSet<Url>,
    queue: VecDeque<Url>,
    invalid: Vec<InvalidUrl>,
}

const TIMEOUT_SECS: u64 = 5;

impl CrawlState {
    fn new(start_url: String) -> Self {
        let mut crawl_state = CrawlState {
            client: ClientBuilder::new()
                .timeout(Duration::from_secs(TIMEOUT_SECS))
                .build()
                .unwrap(),
            base_url: Url::parse(&start_url).unwrap(),
            visited: HashSet::new(),
            queue: VecDeque::new(),
            invalid: Vec::new(),
        };
        crawl_state.enqueue(crawl_state.base_url.clone());
        crawl_state
    }

    fn enqueue(&mut self, url: Url) -> bool {
        if self.visited.insert(url.clone()) {
            self.queue.push_back(url);
            true
        } else {
            false
        }
    }

    fn next_url(&mut self) -> Option<Url> {
        self.queue.pop_front()
    }

    fn add_invalid(&mut self, page_url: String, invalid_url: String) {
        self.invalid.push(InvalidUrl {
            page_url,
            invalid_url,
        });
    }

    fn is_internal(&self, url: &Url) -> bool {
        self.base_url.domain() == url.domain()
    }

    async fn get_html(&self, url: &Url) -> Result<String, Box<dyn std::error::Error>> {
        let html = self.client.get(url.as_str()).send().await?.text().await?;

        Ok(html)
    }

    async fn links_from(&self, url: &Url) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let a = Selector::parse("a").unwrap();

        let html = self.get_html(url).await?;

        Ok(Html::parse_document(&html)
            .select(&a)
            .map(|a| a.attr("href").unwrap_or_default())
            .filter(|u| !u.is_empty())
            .map(|u| u.to_string())
            .collect::<Vec<String>>())
    }
}

fn to_url(url: &Url, u: &str) -> Result<Url, ParseError> {
    if u.starts_with("http://") || u.starts_with("https://") {
        Url::parse(&u)
    } else {
        url.join(&u)
    }
}

async fn run(start_url: String) -> Result<CrawlState, Box<dyn std::error::Error>> {
    let mut crawl_state = CrawlState::new(start_url);
    while let Some(page_url) = crawl_state.next_url() {
        print!(
            "\r\x1b[K>>> check: {page_url}, visited: {}, queue: {}",
            crawl_state.visited.len(),
            crawl_state.queue.len()
        );
        stdout().flush().unwrap();

        if crawl_state.is_internal(&page_url) {
            match crawl_state.links_from(&page_url).await {
                Ok(links) => {
                    for link_url in links {
                        if let Ok(url) = to_url(&page_url, &link_url) {
                            crawl_state.enqueue(url);
                        } else {
                            crawl_state.add_invalid(page_url.to_string(), link_url);
                        }
                    }
                }
                Err(_) => crawl_state.add_invalid(page_url.to_string(), page_url.to_string()),
            }
        } else {
            match crawl_state.get_html(&page_url).await {
                Ok(_) => {
                    // valid: do nothing
                }
                Err(_) => crawl_state.add_invalid(page_url.to_string(), page_url.to_string()),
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
        println!("{}: {}", broken_link.page_url, broken_link.invalid_url);
    }

    Ok(())
}
