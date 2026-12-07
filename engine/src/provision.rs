//! Idempotent Discord guild setup: category, themed channels, digest channels.

use crate::discord::{DiscordClient, discord_channel_name};
use crate::error::EngineResult;
use crate::store::{ChannelRow, Store, ThemeRow};

/// Themes the user wants on Discord (from preferences or interest profile).
pub fn themes_for_provisioning(store: &Store) -> EngineResult<Vec<ThemeRow>> {
    let active = store.active_theme_ids()?;
    let themes = store.themes()?;
    if active.is_empty() {
        return Ok(themes);
    }
    Ok(themes
        .into_iter()
        .filter(|theme| active.contains(&theme.id))
        .collect())
}

/// Create the "Specula" category + one realtime channel per active theme +
/// weekly/daily top channels. Registers rows in SQLite. Idempotent.
pub fn provision_guild(client: &DiscordClient, store: &Store, guild_id: &str) -> EngineResult<()> {
    let category = client.ensure_category(guild_id, "Specula")?;

    let wanted: Vec<(ThemeRow, String)> = themes_for_provisioning(store)?
        .into_iter()
        .filter_map(|theme| {
            let name = discord_channel_name(&theme.name);
            (!name.is_empty()).then_some((theme, name))
        })
        .collect();

    let mut names: Vec<String> = wanted.iter().map(|(_, n)| n.clone()).collect();
    names.push("tops-de-la-semaine".into());
    names.push("tops-du-jour".into());

    let channels = client.ensure_channels(guild_id, &category, &names)?;
    let mut iter = channels.into_iter();

    let active_ids: std::collections::HashSet<String> =
        store.active_theme_ids()?.into_iter().collect();

    for (theme, chan_name) in &wanted {
        let (channel_id, _) = iter.next().expect("aligned with theme names");
        store.delete_channel_named(guild_id, &theme.name)?;
        store.upsert_channel(&ChannelRow {
            id: channel_id.clone(),
            guild_id: guild_id.to_string(),
            name: theme.name.clone(),
            theme_id: Some(theme.id.clone()),
            category_id: Some(category.clone()),
            mode: "realtime".into(),
            template: "standard".into(),
            min_score: 0.68,
            max_articles_per_cycle: 6,
            max_article_age_hours: 48.0,
            digest_hour: None,
            ping_role_id: None,
            ping_user_id: None,
            ping_min_importance: "critical".into(),
            enabled: true,
            last_digest_at: None,
        })?;
        tracing::info!(channel = %chan_name, theme = %theme.id, "discord channel ready");
    }

    // Drop channel rows for themes no longer active (DB only; Discord cleanup is manual).
    if !active_ids.is_empty() {
        for ch in store.channels(false)? {
            if let Some(tid) = &ch.theme_id {
                if !active_ids.contains(tid) && ch.guild_id == guild_id {
                    let _ = store.delete_channel(&ch.id);
                }
            }
        }
    }

    let top_name = "tops-de-la-semaine";
    let (top_id, _) = iter.next().expect("weekly channel aligned");
    store.delete_channel_named(guild_id, top_name)?;
    store.upsert_channel(&ChannelRow {
        id: top_id.clone(),
        guild_id: guild_id.to_string(),
        name: top_name.into(),
        theme_id: None,
        category_id: Some(category.clone()),
        mode: "weekly".into(),
        template: "standard".into(),
        min_score: 0.0,
        max_articles_per_cycle: 10,
        max_article_age_hours: 48.0,
        digest_hour: Some(12),
        ping_role_id: None,
        ping_user_id: None,
        ping_min_importance: "critical".into(),
        enabled: true,
        last_digest_at: None,
    })?;

    let day_name = "tops-du-jour";
    let (day_id, _) = iter.next().expect("daily channel aligned");
    store.delete_channel_named(guild_id, day_name)?;
    store.upsert_channel(&ChannelRow {
        id: day_id.clone(),
        guild_id: guild_id.to_string(),
        name: day_name.into(),
        theme_id: None,
        category_id: Some(category),
        mode: "daily".into(),
        template: "standard".into(),
        min_score: 0.0,
        max_articles_per_cycle: 15,
        max_article_age_hours: 48.0,
        digest_hour: Some(12),
        ping_role_id: None,
        ping_user_id: None,
        ping_min_importance: "critical".into(),
        enabled: true,
        last_digest_at: None,
    })?;

    Ok(())
}