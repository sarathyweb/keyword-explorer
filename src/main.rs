use reqwest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use tokio;
use url::form_urlencoded;
use chrono;
use async_recursion::async_recursion;
use anyhow::Result;

#[derive(Debug, Serialize, Deserialize, Clone)]
struct KeywordResult {
    keyword: String,
    depth: u32,
    found_at_timestamp: String,
}

#[derive(Debug, Serialize)]
struct ExplorationResult {
    seed_keyword: String,
    max_depth: u32,
    total_keywords_found: usize,
    search_timestamp: String,
    keywords: Vec<KeywordResult>,
    keywords_by_depth: std::collections::HashMap<u32, Vec<String>>,
}

struct KeywordExplorer {
    client: reqwest::Client,
    processed_keywords: HashSet<String>,
    results: Vec<KeywordResult>,
    max_depth: u32,
}

impl KeywordExplorer {
    fn new(max_depth: u32) -> Self {
        Self {
            client: reqwest::Client::new(),
            processed_keywords: HashSet::new(),
            results: Vec::new(),
            max_depth,
        }
    }

    async fn explore(&mut self, seed_keyword: &str) -> Result<ExplorationResult> {
        let timestamp = chrono::Utc::now().to_rfc3339();
        
        println!("Starting keyword exploration for: '{}'", seed_keyword);
        println!("Max depth: {}", self.max_depth);
        
        // Start recursive exploration
        self.explore_recursive(seed_keyword, 0).await?;
        
        // Organize results by depth
        let mut keywords_by_depth = std::collections::HashMap::new();
        for result in &self.results {
            keywords_by_depth
                .entry(result.depth)
                .or_insert_with(Vec::new)
                .push(result.keyword.clone());
        }
        
        let exploration_result = ExplorationResult {
            seed_keyword: seed_keyword.to_string(),
            max_depth: self.max_depth,
            total_keywords_found: self.results.len(),
            search_timestamp: timestamp,
            keywords: self.results.clone(),
            keywords_by_depth,
        };
        
        Ok(exploration_result)
    }

    #[async_recursion]
    async fn explore_recursive(&mut self, keyword: &str, current_depth: u32) -> Result<()> {
        // Normalize keyword for duplicate checking
        let normalized_keyword = keyword.trim().to_lowercase();
        
        // Skip if already processed
        if self.processed_keywords.contains(&normalized_keyword) {
            return Ok(());
        }
        
        // Mark as processed
        self.processed_keywords.insert(normalized_keyword.clone());
        
        // Add to results
        let result = KeywordResult {
            keyword: keyword.to_string(),
            depth: current_depth,
            found_at_timestamp: chrono::Utc::now().to_rfc3339(),
        };
        self.results.push(result);
        
        println!("Depth {}: Exploring '{}' (Total found: {})", current_depth, keyword, self.results.len());
        
        // Stop if we've reached max depth
        if current_depth >= self.max_depth {
            return Ok(());
        }
        
        // Get suggestions from Google autocomplete
        match self.get_autocomplete_suggestions(keyword).await {
            Ok(suggestions) => {
                println!("  Found {} suggestions for '{}'", suggestions.len(), keyword);
                
                // Recursively explore each suggestion
                for suggestion in suggestions {
                    if let Err(e) = self.explore_recursive(&suggestion, current_depth + 1).await {
                        eprintln!("Error exploring '{}': {}", suggestion, e);
                        // Continue with other suggestions even if one fails
                    }
                }
            }
            Err(e) => {
                eprintln!("Failed to get suggestions for '{}': {}", keyword, e);
            }
        }
        
        Ok(())
    }

    async fn get_autocomplete_suggestions(&self, query: &str) -> Result<Vec<String>> {
        // Google autocomplete API endpoint
        let encoded_query = form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
        let url = format!("https://suggestqueries.google.com/complete/search?client=chrome&q={}", encoded_query);
        
        // Add a small delay to be respectful to the API
        // tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        
        let response = self.client
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .send()
            .await?;
        
        if !response.status().is_success() {
            anyhow::bail!("API request failed with status: {}", response.status());
        }
        
        let text = response.text().await?;
        
        // Parse the JSONP response
        // Google returns JSONP format, but we can parse it as JSON array
        let parsed: Value = serde_json::from_str(&text)?;
        
        let mut suggestions = Vec::new();
        
        if let Some(array) = parsed.as_array() {
            if array.len() > 1 {
                if let Some(suggestions_array) = array[1].as_array() {
                    for suggestion in suggestions_array {
                        if let Some(suggestion_str) = suggestion.as_str() {
                            // Only add if it's different from the original query
                            if suggestion_str != query && !suggestion_str.trim().is_empty() {
                                suggestions.push(suggestion_str.to_string());
                            }
                        }
                    }
                }
            }
        }
        
        Ok(suggestions)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // Hardcoded seed keyword for now
    let seed_keyword = "aws cost calculator ai";
    let max_depth = 1; // Starting with depth 2 for testing, can increase to 5
    
    println!("=== Keyword Explorer ===");
    println!("Seed keyword: {}", seed_keyword);
    println!("Max depth: {}", max_depth);
    println!();
    
    let mut explorer = KeywordExplorer::new(max_depth);
    
    match explorer.explore(seed_keyword).await {
        Ok(result) => {
            println!("\n=== Exploration Complete ===");
            println!("Total keywords found: {}", result.total_keywords_found);
            
            // Print summary by depth
            println!("\nKeywords by depth:");
            for depth in 0..=max_depth {
                if let Some(keywords) = result.keywords_by_depth.get(&depth) {
                    println!("  Depth {}: {} keywords", depth, keywords.len());
                }
            }
            
            // Print detailed results as JSON
            println!("\n=== Detailed Results (JSON) ===");
            let json_output = serde_json::to_string_pretty(&result)?;
            println!("{}", json_output);
        }
        Err(e) => {
            eprintln!("Exploration failed: {}", e);
            return Err(e);
        }
    }
    
    Ok(())
}
