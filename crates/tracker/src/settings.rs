//! The settings page (D-058): shows and changes `.tracker`, and says how the
//! work in the background is going.

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, TableLike, Value};
use ts_rs::TS;

use crate::AppState;
use crate::commits::CommitsStatus;
use crate::config::{Config, FILE};
use crate::related::EmbeddingsStatus;

/// `GET /api/settings`
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Settings {
    /// The file `.tracker`; empty if there's none.
    pub text: String,
    /// The same as a form. `None` if the file has a mistake, made elsewhere.
    pub form: Option<SettingsForm>,
    /// The mistake.
    pub error: Option<String>,
    pub providers: Vec<ProviderInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsForm {
    pub assistant: ModelForm,
    pub embeddings: ModelForm,
    /// From 0 to 1.
    pub min_similarity: f32,
    /// Show fragments of other notes while writing (D-063).
    pub fragments: bool,
    /// Rank them.
    pub ranking: ModelForm,
    /// Correct misspellings (D-061).
    pub spelling: bool,
    /// More words that are right.
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ModelForm {
    pub on: bool,
    pub provider: String,
    /// `None`: the provider's default.
    pub model: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ProviderInfo {
    pub name: String,
    pub default_model: String,
    /// For ranking.
    pub default_quick_model: String,
    /// `None`: it has no embeddings.
    pub default_embedding_model: Option<String>,
    /// The environment variable for its API key, and whether that's set.
    pub key_variable: String,
    pub has_key: bool,
}

/// Body of `PUT /api/settings`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SettingsRequest {
    /// The file as it was when the change was started.
    pub base: String,
    pub change: SettingsChange,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SettingsChange {
    /// The whole new file.
    Text(String),
    /// Only what differs from the file is changed in it.
    Form(SettingsForm),
}

/// `GET /api/status`
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Status {
    /// `None` if they're off.
    pub embeddings: Option<EmbeddingsStatus>,
    pub commits: CommitsStatus,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{0}")]
    Invalid(String),
    #[error("{FILE} was changed elsewhere; reload the page")]
    Changed,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl ModelForm {
    fn new(config: Option<&crate::config::ModelConfig>) -> Self {
        Self {
            on: config.is_some_and(|c| c.enabled),
            provider: config
                .map_or(ai::Provider::Claude, |c| c.provider)
                .to_string(),
            model: config.and_then(|c| c.model.clone()),
        }
    }
}

impl SettingsForm {
    fn new(config: &Config) -> Self {
        let (assistant, embeddings) = (&config.ai.assistant, &config.ai.embeddings);
        Self {
            assistant: ModelForm::new(assistant.as_ref()),
            embeddings: ModelForm {
                on: embeddings.as_ref().is_some_and(|c| c.enabled),
                provider: embeddings
                    .as_ref()
                    .map_or(ai::Provider::Gemini, |c| c.provider)
                    .to_string(),
                model: embeddings.as_ref().and_then(|c| c.model.clone()),
            },
            min_similarity: embeddings
                .as_ref()
                .map_or(crate::related::MIN_SIMILARITY, |c| c.min_similarity),
            fragments: config.ai.fragments.enabled,
            ranking: ModelForm::new(config.ai.ranking.as_ref()),
            spelling: config.spelling.enabled,
            words: config.spelling.words.clone(),
        }
    }

    /// Changes `text`, a valid `.tracker`, to say this. Comments and whatever
    /// didn't change stay as they are.
    fn apply(&self, text: &str) -> Result<String, String> {
        let old = Self::new(&Config::parse(text)?);
        let mut doc: DocumentMut = text.parse().expect("parsed before");
        if self.assistant != old.assistant {
            set_model(&mut doc, "assistant", &self.assistant, &old.assistant);
        }
        if self.embeddings != old.embeddings {
            set_model(&mut doc, "embeddings", &self.embeddings, &old.embeddings);
        }
        if self.min_similarity != old.min_similarity
            && let Some(table) = section(&mut doc, &["ai", "embeddings"], false)
        {
            // By its shortest text: 0.62 as f32 is 0.6200000047 as f64.
            let number: f64 = self.min_similarity.to_string().parse().expect("a number");
            set(table, "min_similarity", number.into());
        }
        if self.fragments != old.fragments
            && let Some(table) = section(&mut doc, &["ai", "fragments"], true)
        {
            set(table, "enabled", self.fragments.into());
        }
        if self.ranking != old.ranking {
            set_model(&mut doc, "ranking", &self.ranking, &old.ranking);
        }
        if (self.spelling, &self.words) != (old.spelling, &old.words)
            && let Some(table) = section(&mut doc, &["spelling"], true)
        {
            // On is the default, so it's only written over something else.
            if self.spelling != old.spelling && (!self.spelling || table.contains_key("enabled")) {
                set(table, "enabled", self.spelling.into());
            }
            if self.words != old.words {
                set(table, "words", self.words.iter().collect());
            }
        }
        Ok(doc.to_string())
    }
}

/// The table at `path`, such as `[ai.assistant]`, made if it's missing and
/// `create` is set.
fn section<'a>(
    doc: &'a mut DocumentMut,
    path: &[&str],
    create: bool,
) -> Option<&'a mut dyn TableLike> {
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for (i, name) in path.iter().enumerate() {
        if create && !table.contains_key(name) {
            let mut new = toml_edit::Table::new();
            new.set_implicit(i + 1 < path.len()); // no [ai] line
            table.insert(name, Item::Table(new));
        }
        table = table.get_mut(name)?.as_table_like_mut()?;
    }
    Some(table)
}

fn set_model(doc: &mut DocumentMut, name: &str, new: &ModelForm, old: &ModelForm) {
    // What is off and was never set up has nowhere to be written, and no use.
    let Some(table) = section(doc, &["ai", name], new.on) else {
        return;
    };
    if new.provider != old.provider || !table.contains_key("provider") {
        set(table, "provider", new.provider.as_str().into());
    }
    if new.model != old.model {
        match &new.model {
            Some(model) => set(table, "model", model.as_str().into()),
            None => drop(table.remove("model")),
        }
    }
    // On is the default, so it's only written over something else.
    if new.on != old.on && (!new.on || table.contains_key("enabled")) {
        set(table, "enabled", new.on.into());
    }
}

/// Sets a value and keeps the comment after it.
fn set(table: &mut dyn TableLike, key: &str, mut value: Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => drop(table.insert(key, Item::Value(value))),
    }
}

impl AppState {
    fn settings_text(&self) -> anyhow::Result<String> {
        Ok(Config::read(self.repo.root())?.unwrap_or_default())
    }

    pub fn settings(&self) -> anyhow::Result<Settings> {
        let text = self.settings_text()?;
        let (form, error) = match Config::parse(&text) {
            Ok(config) => (Some(SettingsForm::new(&config)), None),
            Err(e) => (None, Some(e)),
        };
        let providers = ai::Provider::ALL.map(|p| ProviderInfo {
            name: p.to_string(),
            default_model: p.default_model().into(),
            default_quick_model: p.default_quick_model().into(),
            default_embedding_model: p.default_embedding_model().map(Into::into),
            key_variable: p.key_variable().into(),
            has_key: (self.env)(p.key_variable()).is_some_and(|key| !key.is_empty()),
        });
        Ok(Settings {
            text,
            form,
            error,
            providers: providers.into(),
        })
    }

    /// Checks a change of `.tracker`, writes it, and puts it into effect.
    pub fn save_settings(&self, req: &SettingsRequest) -> Result<Settings, SettingsError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let old = self.settings_text()?;
        if old != req.base {
            return Err(SettingsError::Changed);
        }
        let text = match &req.change {
            SettingsChange::Text(text) => text.clone(),
            SettingsChange::Form(form) => form.apply(&old).map_err(SettingsError::Invalid)?,
        };
        let config = Config::parse(&text).map_err(SettingsError::Invalid)?;
        let services = config
            .connect(self.env, &self.services())
            .map_err(|e| SettingsError::Invalid(format!("{e:#}")))?;
        if text != old {
            crate::write::atomic_write(self.repo.root(), FILE, &text)
                .map_err(|e| anyhow::Error::from(e).context(format!("writing {FILE}")))?;
            self.commits.edited([FILE]);
        }
        self.set_services(services);
        tracing::info!("settings saved");
        Ok(self.settings()?)
    }

    /// Adds a word to those that are right.
    pub fn add_word(&self, word: &str) -> Result<(), SettingsError> {
        let word = word.trim();
        if word.is_empty() || word.contains(char::is_whitespace) {
            return Err(SettingsError::Invalid("not a word".into()));
        }
        let settings = self.settings()?;
        let invalid = |e| SettingsError::Invalid(format!("{FILE}, {e}"));
        let mut form = settings.form.ok_or(settings.error.unwrap_or_default());
        let form = form.as_mut().map_err(|e| invalid(std::mem::take(e)))?;
        if !form.words.iter().any(|w| w == word) {
            form.words.push(word.into());
            self.save_settings(&SettingsRequest {
                base: settings.text,
                change: SettingsChange::Form(form.clone()),
            })?;
        }
        Ok(())
    }

    pub fn status(&self) -> anyhow::Result<Status> {
        let related = &self.services().related;
        Ok(Status {
            embeddings: related.as_ref().map(|r| r.status()),
            commits: self.commits.status(self.repo.last_commit_time()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(text: &str) -> SettingsForm {
        SettingsForm::new(&Config::parse(text).unwrap())
    }

    const COMMENTED: &str = "\
# My settings
[ai.assistant]
provider = \"claude\"  # the best
# A cheaper one.
model = \"claude-sonnet-5-6\" # for now

[ai.embeddings]
provider   =   \"gemini\"
";

    #[test]
    fn nothing_changed_is_the_same_file() {
        for text in ["", "# only a comment", COMMENTED] {
            assert_eq!(form(text).apply(text).unwrap(), text);
        }
    }

    #[test]
    fn changes_only_what_was_edited() {
        let mut new = form(COMMENTED);
        new.assistant.model = Some("claude-opus-5-6".into());
        new.embeddings.on = false;
        new.min_similarity = 0.62;
        let expected =
            COMMENTED.replace("sonnet", "opus") + "enabled = false\nmin_similarity = 0.62\n";
        let text = new.apply(COMMENTED).unwrap();
        assert_eq!(text, expected);
        assert_eq!(form(&text), new);

        // And on again.
        new.embeddings.on = true;
        let text = new.apply(&text).unwrap();
        assert_eq!(text, expected.replace("false", "true"));
    }

    #[test]
    fn makes_the_sections_that_are_missing() {
        let mut new = form("");
        assert!(!new.assistant.on && !new.embeddings.on);
        new.assistant.model = Some("never used".into());
        assert_eq!(new.apply("").unwrap(), "", "still off");
        new.assistant.model = None;
        new.assistant.on = true;
        let text = new.apply("# Hello\n").unwrap();
        assert_eq!(form(&text), new);
        assert!(text.contains("# Hello\n"), "{text}");
        assert!(
            text.contains("[ai.assistant]\nprovider = \"claude\"\n"),
            "{text}"
        );
        assert!(!text.contains("[ai]"), "{text}");
    }

    #[test]
    fn changes_what_is_shown_while_writing() {
        let mut new = form(COMMENTED);
        assert!(new.fragments && !new.ranking.on);
        new.fragments = false;
        new.ranking.on = true;
        let text = new.apply(COMMENTED).unwrap();
        assert_eq!(form(&text), new, "{text}");
        assert!(text.contains("[ai.fragments]\nenabled = false\n"), "{text}");
        assert!(
            text.contains("[ai.ranking]\nprovider = \"claude\"\n"),
            "{text}"
        );
    }

    #[test]
    fn changes_the_spelling_settings() {
        let mut new = form(COMMENTED);
        assert!(new.spelling);
        new.words = vec!["traefik".into()];
        let text = new.apply(COMMENTED).unwrap();
        let expected = format!("{COMMENTED}\n[spelling]\nwords = [\"traefik\"]\n");
        assert_eq!(text, expected);
        new.spelling = false;
        let text = new.apply(&text).unwrap();
        assert_eq!(text, format!("{expected}enabled = false\n"));
        assert_eq!(form(&text), new);
        new.spelling = true;
        new.words.clear();
        assert_eq!(form(&new.apply(&text).unwrap()), new);
    }

    #[test]
    fn a_model_can_be_taken_back_and_tables_written_otherwise() {
        let mut new = form(COMMENTED);
        new.assistant.model = None;
        let text = new.apply(COMMENTED).unwrap();
        assert!(!text.contains("model"), "{text}");
        assert_eq!(form(&text), new);

        let inline = "ai = { assistant = { provider = \"claude\" } }\n";
        let mut new = form(inline);
        new.assistant.provider = "gemini".into();
        new.embeddings.on = true;
        let text = new.apply(inline).unwrap();
        assert_eq!(form(&text), new, "{text}");
    }
}
