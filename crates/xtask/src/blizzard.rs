//! `cargo xtask blizzard sync`: refreshes every piece of Blizzard's data the repository vendors,
//! for the diff to be reviewed and committed. Nothing reads Blizzard at run time: the server
//! embeds the item snapshot and loads it on migrate, and the web app serves the rest as files.
//!
//! - [`items`]: the item mirror's snapshot, from the Game Data API: the items the bosses' loot
//!   tables list by id in `data/raids.json`. [`search`] finds an item's id by its name.
//! - [`classes`]: the class and talent tree icons, from the render service.
//!
//! The Game Data API is read in WoW: Forever's namespace ([`api::NAMESPACE`]). Until the API
//! serves it, the items are skipped and left as they are.
//!
//! The Game Data API's credentials are the `battlenet` sign-in client's, from
//! `BATTLENET_CLIENT_ID` and `BATTLENET_CLIENT_SECRET`, in the environment or the repository's
//! gitignored `.env`: it takes a client credentials token from the same client. The render service needs none.

mod api;
mod classes;
mod items;

use std::path::Path;

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Part {
    Items,
    Classes,
}

/// `name` from the environment, else from the gitignored `.env` at the repository's root
/// (`NAME=value` lines; `#` starts a comment).
fn required_env(name: &str) -> Result<String> {
    if let Ok(value) = std::env::var(name) {
        return Ok(value);
    }
    let path = crate::workspace_dir().join(".env");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| env_file_value(&text, name))
        .with_context(|| format!("{name} is not set, here or in {}", path.display()))
}

fn env_file_value(text: &str, name: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().trim_matches('"').to_string())
}

/// Prints the items the API finds for `name`, exact matches first, with their ids.
#[tokio::main]
pub async fn search(name: &str) -> Result<()> {
    let client = api::Client::new(
        api::http_client()?,
        &required_env("BATTLENET_CLIENT_ID")?,
        &required_env("BATTLENET_CLIENT_SECRET")?,
    )
    .await?;
    if !client.serves_namespace().await? {
        anyhow::bail!("the API does not serve {} yet", api::NAMESPACE);
    }
    let wanted = name.trim().to_lowercase();
    let mut found = client.search_name(name).await?;
    found.sort_by_key(|item| (item.name.to_lowercase() != wanted, item.id));
    if found.is_empty() {
        eprintln!("no items found for {name:?}");
    }
    for item in found {
        println!(
            "{:>8}  {}  ({} {}, {} {}, item level {})",
            item.id,
            item.name,
            item.quality,
            item.item_subclass,
            item.slot,
            if item.is_equippable {
                "equippable"
            } else {
                "not equippable"
            },
            item.item_level,
        );
    }
    Ok(())
}

/// Syncs `parts`, or everything when it is empty.
#[tokio::main]
pub async fn sync(workspace: &Path, parts: &[Part]) -> Result<()> {
    let wants = |part| parts.is_empty() || parts.contains(&part);
    let http = api::http_client()?;
    if wants(Part::Items) {
        let client = api::Client::new(
            http.clone(),
            &required_env("BATTLENET_CLIENT_ID")?,
            &required_env("BATTLENET_CLIENT_SECRET")?,
        )
        .await?;
        if !client.serves_namespace().await? {
            eprintln!(
                "items: the API does not serve {} yet; left as they are",
                api::NAMESPACE
            );
        } else {
            items::sync(workspace, &client).await?;
        }
    }
    if wants(Part::Classes) {
        classes::sync(workspace, &http).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_env_files() {
        let text = "# a comment\nA=1\nB = \"two\"\n#C=3\n";
        assert_eq!(super::env_file_value(text, "A").as_deref(), Some("1"));
        assert_eq!(super::env_file_value(text, "B").as_deref(), Some("two"));
        assert_eq!(super::env_file_value(text, "C"), None);
    }
}
