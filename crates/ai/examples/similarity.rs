//! Shows how similar a provider's model finds made-up queries and notes, to
//! choose `MIN_SIMILARITY` in `crates/tracker/src/related.rs`:
//!
//! ```sh
//! GEMINI_API_KEY=... cargo run -p ai --example similarity -- gemini
//! ```

use ai::{Provider, Purpose};

const QUERIES: [&str; 6] = ["gifts", "bicycle", "doctor", "vacation", "money", "cooking"];
const NOTES: [&str; 12] = [
    "Christmas",
    "Bought presents for Anna.",
    "Fix bike",
    "The rear tyre is flat again.",
    "Dentist",
    "Annual check-up at the clinic on Monday.",
    "Plan trip",
    "Book the hotel in Lisbon.",
    "Tax return",
    "Recipes",
    "Project Alpha",
    "Renew passport",
];

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let name = std::env::args()
        .nth(1)
        .ok_or("usage: similarity PROVIDER")?;
    let provider: Provider = name.parse()?;
    let key = std::env::var(provider.key_variable())
        .map_err(|_| format!("set {}", provider.key_variable()))?;
    let embedder = provider.embedder(&key, None)?;

    let owned = |texts: &[&str]| texts.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let queries = embedder.embed(&owned(&QUERIES), Purpose::Query).await?;
    let notes = embedder.embed(&owned(&NOTES), Purpose::Document).await?;
    for (query, q) in QUERIES.iter().zip(&queries) {
        let similarity = |n: &Vec<f32>| q.iter().zip(n).map(|(a, b)| a * b).sum::<f32>();
        let mut scores: Vec<_> = notes.iter().map(similarity).zip(NOTES).collect();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("{query}");
        for (score, note) in scores {
            println!("  {score:.3} {note}");
        }
    }
    Ok(())
}
