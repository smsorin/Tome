//! Tries a real provider. This sends the text to it, and costs a little:
//!
//! ```sh
//! GEMINI_API_KEY=... cargo run -p ai --example try_provider -- gemini "Why is the sky blue?"
//! ```

use ai::{Error, Provider, Purpose, Question};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(provider), Some(text)) = (args.next(), args.next()) else {
        return Err("usage: try_provider PROVIDER TEXT".into());
    };
    let provider: Provider = provider.parse()?;
    let key = std::env::var(provider.key_variable())
        .map_err(|_| format!("set {}", provider.key_variable()))?;

    let question = Question {
        instructions: Some("Answer in one short paragraph.".into()),
        context: Vec::new(),
        text: text.clone(),
        quick: false,
    };
    println!(
        "{:#?}",
        provider.assistant(&key, None)?.ask(&question).await?
    );

    match provider.embedder(&key, None) {
        Ok(embedder) => {
            let vectors = embedder.embed(&[text], Purpose::Query).await?;
            println!("{}: {:?}...", embedder.model(), &vectors[0][..4]);
        }
        Err(e @ Error::NoEmbeddings(_)) => println!("{e}"),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
