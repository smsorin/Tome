//! Tries the prompt that ranks fragments of other notes (D-063) on made-up
//! ones: are the right ones first, how long does it take, how many tokens?
//! This sends them to the provider, and costs a little:
//!
//! ```sh
//! ANTHROPIC_API_KEY=... cargo run -p tracker --example ranking -- claude [MODEL]
//! ```

use std::time::Instant;

use ai::Provider;
use tracker::fragments::{RankingRequest, question};

const FRAGMENTS: [&str; 8] = [
    "Kitchen: Decided on the oak worktop, the stone one is too heavy for the cabinets",
    "2026/11/03: The plumber needs the sink's size two weeks ahead",
    "Recipes: Bake the bread at 230 degrees",
    "Holidays: The house in Lisbon has a tiny kitchen",
    "Budget: 14,000 left for the kitchen, without the appliances",
    "2026/10/12: Anna is allergic to walnuts",
    "Bike: The rear tyre is flat again",
    "Work: The team meeting moves to the kitchen on the second floor",
];

/// Above the entry, the entry, and the numbers that should come first.
const ENTRIES: [(&str, &str, &str); 4] = [
    ("Kitchen", "Order the worktop this week?", "1, 5"),
    ("Kitchen", "Call him about the sink", "2"),
    ("Christmas", "Which cake for Anna", "6"),
    ("", "Learn to play the accordion", "none"),
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let provider: Provider = args.next().unwrap_or_default().parse()?;
    let model = args.next();
    let key = std::env::var(provider.key_variable())?;
    let model = model.as_deref().unwrap_or(provider.default_quick_model());
    let assistant = provider.assistant(&key, Some(model))?;
    for (parent, text, expected) in ENTRIES {
        let start = Instant::now();
        let request = RankingRequest {
            text: text.into(),
            parents: vec![parent.into()],
            fragments: FRAGMENTS.map(Into::into).into(),
        };
        let answer = assistant.ask(&question(&request)).await?;
        println!("{text}\n  expected {expected}, got {}", answer.text);
        println!("  {:.1?}, {:?}", start.elapsed(), answer.usage);
    }
    Ok(())
}
