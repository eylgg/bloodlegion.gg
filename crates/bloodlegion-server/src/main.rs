mod api;
mod auth;
mod availability;
mod characters;
mod cleaner;
mod cli;
mod crypto;
mod discord;
mod error;
mod extract;
mod fallbacks;
mod game_items;
mod guild;
mod local_time;
mod newtype;
mod observability;
mod problem;
mod questions;
mod raids;
mod result;
mod slug;
mod state;
mod uri;
mod users;
mod well_known;
mod wow;

use anyhow::Context;
use axum::Router;
use clap::{Parser, Subcommand};
use sqlx::postgres::PgPool;
use std::time::Duration;
use tower::ServiceBuilder;
use tower_http::trace::TraceLayer;

use crate::{
    error::Error,
    problem::{IntoProblemResponse, Problem},
    result::Result,
    slug::Slug,
    state::State,
    uri::{HttpsUrl, RedirectUri},
};

/// The server, and the admin commands that run against the same database. With no subcommand it
/// applies pending migrations and serves.
#[derive(Debug, clap::Parser)]
#[command(name = "bloodlegion-server")]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Apply pending database migrations, then load the item snapshot if it changed (the server
    /// also does this on start).
    Migrate,
    /// Undo migrations down to `target` (a migration version).
    MigrateUndo { target: i64 },
    /// Rotate the JWT signing key; running instances pick the new key up live.
    RotateJwk,
    /// Create a superuser with a random local password, printed to stdout. Only useful while
    /// local login is enabled; once Battle.net is the login source, promote a user instead.
    CreateSuperuser {
        username: String,
        /// The account email. Optional: an account may have none.
        #[arg(long)]
        email: Option<String>,
    },
    /// Manage accounts.
    Users {
        #[command(subcommand)]
        command: UsersCommand,
    },
    /// Enable or disable local username/password login.
    Passwords {
        #[command(subcommand)]
        command: PasswordsCommand,
    },
    /// Characters.
    Characters {
        #[command(subcommand)]
        command: CharactersCommand,
    },
    /// Manage the OAuth2 / OpenID Connect login sources, such as Battle.net.
    Oauth2Providers {
        #[command(subcommand)]
        command: ProvidersCommand,
    },
    /// Manage the apps that sign people in with their Blood Legion account.
    Oauth2Clients {
        #[command(subcommand)]
        command: ClientsCommand,
    },
}

#[derive(Debug, Subcommand)]
enum ClientsCommand {
    /// Register an app. For the Blood Legion client: `--name "Blood Legion client" --public
    /// --redirect-uri http://127.0.0.1/callback --auto-consent "openid roster"` (a loopback
    /// redirect URI takes any port).
    Add {
        #[arg(long)]
        name: String,
        /// Where the app may send people back to after they sign in; repeat for several.
        #[arg(long = "redirect-uri", required = true)]
        redirect_uris: Vec<String>,
        /// A public client (an app on someone's own computer): no secret, PKCE only.
        #[arg(long)]
        public: bool,
        /// Space-delimited scopes to grant without the consent screen.
        #[arg(long)]
        auto_consent: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum UsersCommand {
    /// List every account.
    List,
    /// Make an account a superuser (the admin role: it unlocks every admin endpoint).
    Promote { username: String },
    /// Remove an account's superuser status.
    Demote { username: String },
    /// Set an account's guild rank: leader, officer, raider, trial, member, friend, or public.
    /// Leaders and officers run raids and record loot.
    Rank { username: String, rank: String },
    /// Suspend an account: its sessions stop resolving and it can no longer log in.
    Disable { username: String },
    /// Lift an account's suspension.
    Enable { username: String },
    /// Rename an account. The new name follows the signup rules (2 to 32 characters, a letter
    /// then letters and digits, not reserved, not taken); changing only its capitalization is
    /// allowed.
    Rename {
        username: String,
        new_username: String,
    },
    /// List the members with Battle.net connected that no sign-in has read characters from (they
    /// signed in before the read went live, or play no WoW: Forever), with their signed-in
    /// sessions. With `--sign-out`, signs those sessions out, so their next visit is a fresh
    /// Battle.net sign-in that reads their characters.
    BattlenetUnread {
        #[arg(long)]
        sign_out: bool,
    },
    /// List the WoW characters on a user's Battle.net account, using the token from their latest
    /// sign-in (which needs the `wow.profile` scope). Also shows that token's status.
    Characters {
        username: String,
        /// The provider the user signed in through.
        #[arg(long, default_value = "battlenet")]
        provider: String,
        /// The Battle.net region the account plays in: us, eu, kr, or tw.
        #[arg(long, default_value = "us")]
        region: String,
        /// The profile API namespace, which selects the game: `profile-forever-<region>` (the
        /// default) is WoW: Forever, `profile-<region>` retail, `profile-classic1x-<region>`
        /// Classic Era, `profile-classic-<region>` progression Classic.
        #[arg(long)]
        namespace: Option<String>,
        #[arg(long, default_value = "en_US")]
        locale: String,
        /// Print the API's JSON as it answered instead of the table, to see what the table leaves
        /// out (fields it does not read).
        #[arg(long)]
        raw: bool,
        /// Also print each character's protected profile
        /// (`/profile/user/wow/protected-character/{realm}-{id}`, read with the member's own
        /// token), as the API answered it: the listing's link for each character.
        #[arg(long)]
        protected: bool,
    },
}

#[derive(Debug, Subcommand)]
enum CharactersCommand {
    /// Make test characters linked to no member: four of each class ("Shaman One" through
    /// "Shaman Four"), their two specs covering all three of the class's, with talents. Skips
    /// names already taken. Then two past raids of them in each zone without any yet, with loot
    /// from every boss.
    Seed,
    /// Remove the test raids and loot `seed` makes, then its characters, except any that raided
    /// or won loot with real characters.
    Unseed,
    /// Print what the armory says of a character, by its page name (`eyl-gg`).
    Armory {
        name: String,
        /// Print the API's JSON as it answered.
        #[arg(long)]
        raw: bool,
    },
    /// Look up every character in the armory and list where the site differs.
    ArmoryCheck {
        /// Fill in what the site lacks: a race or sex not recorded, a lower level.
        #[arg(long)]
        fill: bool,
    },
}

#[derive(Debug, Subcommand)]
enum PasswordsCommand {
    /// Whether local username/password login is enabled.
    Status,
    /// Allow logging in with a username and password.
    Enable,
    /// Refuse username/password login. Only allowed while another login source (an OAuth2
    /// provider) is enabled, so nobody gets locked out.
    Disable,
}

// `Add` carries every flag of a provider while the others carry a slug at most; the enum is built
// once from the command line, so the size spread is irrelevant.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Subcommand)]
enum ProvidersCommand {
    /// List the configured providers.
    List,
    /// Register an OAuth2 or OpenID Connect provider. For Battle.net:
    /// `--slug battlenet --name Battle.net --issuer https://oauth.battle.net/oauth
    /// --scope "openid wow.profile" --allow-registration`.
    Add {
        #[arg(long)]
        slug: String,
        #[arg(long)]
        name: String,
        /// The OIDC issuer (the discovery anchor). Omit it for a plain OAuth2 provider, which
        /// then needs the three endpoints and a `subject` claim mapping instead.
        #[arg(long)]
        issuer: Option<String>,
        #[arg(long)]
        client_id: String,
        #[arg(long)]
        client_secret: String,
        /// Space-delimited scopes to request; defaults to `openid email profile`.
        #[arg(long)]
        scope: Option<String>,
        /// A claim mapping entry, `claim=target`. Targets: username, email, first_name,
        /// last_name, is_email_verified, subject. Omit every entry to use the standard OpenID
        /// Connect mapping. A provider that asserts no usable username (Battle.net) needs no
        /// mapping: the person chooses their username on first sign-in. Append `:normalize` to a
        /// username mapping to coerce the value into the username shape instead
        /// (`battletag=username:normalize` turns `Name#1234` into `Name1234`).
        #[arg(long = "claim")]
        claims: Vec<String>,
        #[arg(long)]
        authorization_endpoint: Option<String>,
        #[arg(long)]
        token_endpoint: Option<String>,
        #[arg(long)]
        userinfo_endpoint: Option<String>,
        /// New users may register through this provider.
        #[arg(long)]
        allow_registration: bool,
        /// A login may auto-link to an existing account by verified email.
        #[arg(long)]
        allow_auto_connection: bool,
        /// Treat the emails this provider asserts as verified.
        #[arg(long)]
        trust_email_verified: bool,
        /// Users may disconnect this provider from their account.
        #[arg(long)]
        allow_disconnection: bool,
        /// A first login may claim an unclaimed account by its asserted username.
        #[arg(long)]
        allow_unclaimed_username_connection: bool,
    },
    /// Remove a provider (and every credential linked through it).
    Remove { slug: String },
    /// Change a provider's flags. `--allow-disconnection true` lets members unlink accounts at it
    /// from their profile (never their last way to sign in); `--allow-multiple-connections true`
    /// lets each member link more than one account at it (Battle.net), where by default they link
    /// one (Discord); `--connection-only true` makes it only ever linked from the profile, never a
    /// way to sign in (Discord).
    Update {
        slug: String,
        #[arg(long)]
        allow_registration: Option<bool>,
        #[arg(long)]
        allow_disconnection: Option<bool>,
        #[arg(long)]
        allow_multiple_connections: Option<bool>,
        #[arg(long)]
        connection_only: Option<bool>,
    },
}

/// Spawns a task that listens on a Postgres `NOTIFY` channel and runs `handler` for every
/// notification, backing off briefly on a transient recv error. A connect or `LISTEN` failure
/// logs and ends the task. The JWK hot-reload is built on this.
fn spawn_pg_listener<F, Fut>(pool: PgPool, channel: &'static str, mut handler: F)
where
    F: FnMut(sqlx::postgres::PgNotification) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send,
{
    tokio::spawn(async move {
        let mut listener = match sqlx::postgres::PgListener::connect_with(&pool).await {
            Ok(listener) => listener,
            Err(err) => {
                tracing::error!(error = %err, channel, "pg listener: connect failed");
                return;
            }
        };
        if let Err(err) = listener.listen(channel).await {
            tracing::error!(error = %err, channel, "pg listener: LISTEN failed");
            return;
        }
        loop {
            match listener.recv().await {
                Ok(notification) => handler(notification).await,
                Err(err) => {
                    tracing::error!(error = %err, channel, "pg listener: recv failed");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    });
}

fn router(state: State) -> Router {
    Router::new()
        .nest("/api", api::router())
        .nest("/auth", auth::router())
        .nest("/.well-known", well_known::router())
        .method_not_allowed_fallback(fallbacks::method_not_allowed_fallback)
        .fallback(fallbacks::fallback)
        .with_state(state)
}

#[tokio::main]
async fn serve() -> Result<()> {
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], 8080));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding TCP listener on {addr}"))?;
    let local_addr = listener
        .local_addr()
        .context("reading listener local address")?;
    tracing::debug!("Listening on http://{local_addr}");

    let state = State::new().await?;

    // Hot-swap the in-memory signing key when a `rotate-jwk` run signals a rotation, so it takes
    // effect live across every instance without a restart.
    let signer_state = state.clone();
    spawn_pg_listener(state.pool.clone(), "jwk_rotated", move |_| {
        let state = signer_state.clone();
        async move {
            match state.reload_active_signer().await {
                Ok(()) => tracing::info!("reloaded active signing key after rotation"),
                Err(err) => tracing::error!(error = %err, "jwk rotation listener: reload failed"),
            }
        }
    });
    cleaner::spawn(state.pool.clone());
    discord::spawn(state.clone());

    let router = router(state);
    let app = router.layer(ServiceBuilder::new().layer(TraceLayer::new_for_http().on_request(())));
    // `into_make_service_with_connect_info` exposes the socket peer address as a `ConnectInfo`
    // extension, the fallback source for session IP capture when there is no `X-Forwarded-For`
    // header (see `extract::ClientInfo`).
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .context("serving HTTP")?;
    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse();
    observability::init();

    match args.command {
        None => {
            cli::migrate()?;
            serve()
        }
        Some(Command::Migrate) => cli::migrate(),
        Some(Command::MigrateUndo { target }) => cli::migrate_undo(target),
        Some(Command::RotateJwk) => cli::rotate_jwk(),
        Some(Command::CreateSuperuser { username, email }) => {
            cli::create_superuser(username, email)
        }
        Some(Command::Users { command }) => match command {
            UsersCommand::List => cli::users_list(),
            UsersCommand::Promote { username } => cli::users_set_superuser(username, true),
            UsersCommand::Demote { username } => cli::users_set_superuser(username, false),
            UsersCommand::Rank { username, rank } => cli::users_set_rank(username, rank),
            UsersCommand::Disable { username } => cli::users_set_disabled(username, true),
            UsersCommand::Enable { username } => cli::users_set_disabled(username, false),
            UsersCommand::Rename {
                username,
                new_username,
            } => cli::users_rename(username, new_username),
            UsersCommand::BattlenetUnread { sign_out } => cli::users_battlenet_unread(sign_out),
            UsersCommand::Characters {
                username,
                provider,
                region,
                namespace,
                locale,
                raw,
                protected,
            } => cli::users_characters(
                username, provider, region, namespace, locale, raw, protected,
            ),
        },
        Some(Command::Characters { command }) => match command {
            CharactersCommand::Seed => cli::characters_seed(),
            CharactersCommand::Unseed => cli::characters_unseed(),
            CharactersCommand::Armory { name, raw } => cli::characters_armory(name, raw),
            CharactersCommand::ArmoryCheck { fill } => cli::characters_armory_check(fill),
        },
        Some(Command::Passwords { command }) => match command {
            PasswordsCommand::Status => cli::passwords_status(),
            PasswordsCommand::Enable => cli::passwords_set_enabled(true),
            PasswordsCommand::Disable => cli::passwords_set_enabled(false),
        },
        Some(Command::Oauth2Clients { command }) => match command {
            ClientsCommand::Add {
                name,
                redirect_uris,
                public,
                auto_consent,
            } => cli::clients_add(name, redirect_uris, public, auto_consent),
        },
        Some(Command::Oauth2Providers { command }) => match command {
            ProvidersCommand::List => cli::providers_list(),
            ProvidersCommand::Add {
                slug,
                name,
                issuer,
                client_id,
                client_secret,
                scope,
                claims,
                authorization_endpoint,
                token_endpoint,
                userinfo_endpoint,
                allow_registration,
                allow_auto_connection,
                trust_email_verified,
                allow_disconnection,
                allow_unclaimed_username_connection,
            } => cli::providers_add(cli::custom_provider(cli::CustomProvider {
                slug,
                name,
                issuer,
                client_id,
                client_secret,
                scope,
                claims,
                authorization_endpoint,
                token_endpoint,
                userinfo_endpoint,
                allow_registration,
                allow_auto_connection,
                trust_email_verified,
                allow_disconnection,
                allow_unclaimed_username_connection,
            })?),
            ProvidersCommand::Remove { slug } => cli::providers_remove(slug),
            ProvidersCommand::Update {
                slug,
                allow_registration,
                allow_disconnection,
                allow_multiple_connections,
                connection_only,
            } => cli::providers_update(
                slug,
                allow_registration,
                allow_disconnection,
                allow_multiple_connections,
                connection_only,
            ),
        },
    }
}
