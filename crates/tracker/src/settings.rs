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

impl SettingsForm {
    fn new(config: &Config) -> Self {
        let (assistant, embeddings) = (&config.ai.assistant, &config.ai.embeddings);
        Self {
            assistant: ModelForm {
                on: assistant.as_ref().is_some_and(|c| c.enabled),
                provider: assistant
                    .as_ref()
                    .map_or(ai::Provider::Claude, |c| c.provider)
                    .to_string(),
                model: assistant.as_ref().and_then(|c| c.model.clone()),
            },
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
            && let Some(table) = section(&mut doc, "embeddings", false)
        {
            // By its shortest text: 0.62 as f32 is 0.6200000047 as f64.
            let number: f64 = self.min_similarity.to_string().parse().expect("a number");
            set(table, "min_similarity", number.into());
        }
        Ok(doc.to_string())
    }
}

/// `[ai.<name>]`, made if it's missing and `create` is set.
fn section<'a>(
    doc: &'a mut DocumentMut,
    name: &str,
    create: bool,
) -> Option<&'a mut dyn TableLike> {
    if create {
        let mut ai = toml_edit::Table::new();
        ai.set_implicit(true); // no [ai] line
        let ai = doc.entry("ai").or_insert(Item::Table(ai));
        let ai = ai.as_table_like_mut()?;
        ai.entry(name).or_insert(toml_edit::table());
    }
    doc.get_mut("ai")?.get_mut(name)?.as_table_like_mut()
}

fn set_model(doc: &mut DocumentMut, name: &str, new: &ModelForm, old: &ModelForm) {
    // What is off and was never set up has nowhere to be written, and no use.
    let Some(table) = section(doc, name, new.on) else {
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
