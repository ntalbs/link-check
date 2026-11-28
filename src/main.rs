use reqwest::{Client, ClientBuilder} ;
use scraper::{Html, Selector};
use std::{collections::{HashSet, VecDeque}, io, time::Duration};
use url::Url;

struct CrawlState {
    client: Client,
    base_url: Url,
    visited: HashSet<Url>,
    queue: VecDeque<Url>,
    invalid: Vec<String>,
}

impl CrawlState {
    fn new(start_url: String) -> Self {
        let mut crawl_state = CrawlState {
            client: ClientBuilder::new()
                .timeout(Duration::from_secs(10))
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

    fn add_invalid(&mut self, invalid_url: String) {
        self.invalid.push(invalid_url);
    }

    fn is_internal(&self, url: &Url) -> bool {
        self.base_url.domain() == url.domain()
    }

    async fn get_html(&self, url: &Url) -> Result<String, Box<dyn std::error::Error>> {
        let html = self.client
            .get(url.as_str())
            .send()
            .await?
            .text()
            .await?;

        Ok(html)
    }

    async fn links_from(&self, url: &Url) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let a = Selector::parse("a").unwrap();

        let html = self.get_html(url).await?;

        Ok(Html::parse_document(&html).select(&a)
            .map(|a| a.attr("href").unwrap_or_default())
            .filter(|u| !u.is_empty())
            .map(|u| u.to_string())
            .collect::<Vec<String>>())
    }

}



async fn run(start_url: String) -> Result<CrawlState, Box<dyn std::error::Error>> {
    let mut crawl_state = CrawlState::new(start_url);
    while let Some(page_url) = crawl_state.next_url() {

        /////
        println!(">>> {page_url}, visited: {}, queue: {}", crawl_state.visited.len(), crawl_state.queue.len());
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        /////

        if crawl_state.is_internal(&page_url) {
            // fetch the doc and extract links
            print!(">>> internal: ");
            match crawl_state.links_from(&page_url).await {
                Ok(links) => {
                    println!("valid");

                    for link_url in links {
                        if link_url.starts_with("http://") || link_url.starts_with("https://") {
                            crawl_state.enqueue(Url::parse(&link_url)?);
                        } else {
                            crawl_state.enqueue(page_url.join(&link_url)?);
                        }
                    }
                }
                Err(_) => {
                    println!("invalid");
                    crawl_state.add_invalid(page_url.to_string())
                }

            }
        } else {
            // just check if the link is valid
            print!(">>> external: ");
            match crawl_state.get_html(&page_url).await {
                Ok(_) => {
                    println!("valid")
                }
                Err(_) => {
                    println!("invalid");
                    crawl_state.add_invalid(page_url.to_string())
                }
            }
        }

    }

    Ok(crawl_state)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let crawl_state = run("https://ntalbs.github.io".to_string()).await?;

    for broken_link in crawl_state.invalid {
        println!("{broken_link}");
    }

    Ok(())
}
