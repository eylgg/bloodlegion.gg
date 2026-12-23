# Blood Legion

The website for Blood Legion, at [bloodlegion.com](https://bloodlegion.com).

## Layout

- `apps/web`: the SvelteKit site, built with the Node adapter and shipped as the `bloodlegion-web`
  image. It serves the pages and forwards `/api`, `/auth`, and `/.well-known` to the backend.
- `apps/addon`: the in-game addon, `BloodLegion`, for WoW: Forever only (interface 16001, in
  `BloodLegion_Forever.toc` and `BloodLegion_Camelot.toc`, Forever's internal name; the two are
  kept the same). It saves the guild roster for the client (`/bl` shows what it has; `/bl debug` prints what the
  game tells addons about the player, the roster, and Forever's own functions, and saves it in
  `BloodLegionDB.debug` on `/reload`, for working out Forever's formats). Its icon,
  `Claws.tga`, is the site's `claws-512.png` at 128×128. Copy or link `apps/addon/BloodLegion` into
  the game's `_forever_/Interface/AddOns`. Sub-addons sit beside it, each in its own folder (which
  WoW needs) with `## Dependencies` and `## Group: BloodLegion`, and add `/bl` commands through
  the core's `BloodLegion.commands`: `BloodLegion_GCD` ("Blood Legion - GCD") is a timeline
  scrolling right to left over the last 8 seconds: each spell you pressed that started a global
  cooldown, with a bar as long as that GCD, so gaps show; procs and off-GCD presses are left out
  (`/bl gcd` to unlock and move it; `/bl gcd probe` prints what Forever's API gives it, secret
  values in combat included, and saves it in `BloodLegionGCDDB.probe`).
- `crates/bloodlegion-server`: the backend (Rust, axum, Postgres), shipped as the `bloodlegion-server` image.
  Accounts and sessions, username/password login, OAuth2 / OpenID Connect login sources such as
  Battle.net, and an OpenID Connect provider so other guild tools can sign people in with their
  Blood Legion account. The same binary is the admin CLI.
- `crates/bloodlegion-client`: the companion app on the computer that plays. It sends the roster
  the addon saved to the site, for the race to 60 (see [The race to 60](#the-race-to-60)).
- `crates/bloodlegion-watcher`: Blood Legion Watcher, a window for a second screen that follows
  the game's combat log (`/combatlog`, with Advanced Combat Logging on) and shows, for each buff
  it watches, whose is on you with the time left, everyone casting it, and who in your group is
  missing it. Addons cannot see a buff's caster in combat any more; the log file still can. It
  watches Battle Shout unless given `--buff "NAME=SECONDS"` (again for each buff; the log does not
  say how long a buff lasts). `cargo run -p bloodlegion-watcher --release`, or `--game` if the game
  is not in its default folder.
- `crates/bloodlegion-macros`: the `Problem` derive the backend's error responses use.
- `crates/xtask`: the local dev stack and image builds (`cargo xtask ...`).

## Local Development

The dev stack is a Postgres container, managed by the Rust `xtask` (needs `podman`):

```sh
cargo xtask dev up      # start postgres (idempotent)
cargo xtask dev status  # what is running
cargo xtask dev down    # stop, keeping data
cargo xtask dev reset   # stop and delete data; the next `up` starts fresh
```

The backend reads its configuration from the environment, e.g. a gitignored
`crates/bloodlegion-server/.env`:

```sh
ORIGIN=https://bloodlegion.localhost
DATABASE_URL=postgres://bloodlegion@localhost:5432/bloodlegion
ENCRYPTION_KEY=   # a 32-byte key, base64: openssl rand -base64 32
```

`ENCRYPTION_KEY` encrypts secrets at rest (provider client secrets, the JWT signing key). Then:

```sh
cargo run -p bloodlegion-server   # applies migrations and serves on :8080
pnpm -C apps/web dev       # the site on :5173
```

Server-side page loads reach the backend at `BACKEND_URL` (default `http://localhost:8080`).
The browser's own API calls need the reverse proxy in front of both, which is what the `Caddyfile`
does for `bloodlegion.localhost`. TLS for it uses `mkcert`. On macOS:

```sh
brew install mkcert
brew install nss # in addition, if using Firefox
```

Trust its certificate authority, then generate the certificate the `Caddyfile` serves
(the two files are gitignored):

```sh
mkcert -install
mkcert -cert-file .cert.pem -key-file .key.pem bloodlegion.localhost
```

With the backend and `pnpm dev` running, `caddy run` serves the site at
<https://bloodlegion.localhost>.

### Tests

```sh
cargo test --workspace        # needs DATABASE_URL: each test gets a throwaway database
pnpm -C apps/web test:e2e     # Playwright, against a production build; no backend needed
```

The backend's queries are checked against the database at compile time. After changing one, run
`cargo sqlx prepare -- --all-targets` inside `crates/bloodlegion-server` (needs
`cargo install sqlx-cli`) to refresh the offline data in its `.sqlx`, which is what the container
and CI builds compile against.

## Accounts and login

Everything an operator does is a subcommand of the `bloodlegion-server` binary, run with the server's
environment (in the container: `podman exec <container> bloodlegion-server ...`).

Bootstrap, from a fresh database:

1. Register Battle.net as the login source. Create an OAuth client at
   <https://develop.battle.net> with the redirect URL `<ORIGIN>/auth/oauth2/callback`, then:

   ```sh
   bloodlegion-server oauth2-providers add \
       --slug battlenet --name Battle.net \
       --issuer https://oauth.battle.net/oauth --client-id ... --client-secret ... \
       --scope "openid wow.profile" --allow-registration
   bloodlegion-server oauth2-providers update battlenet --allow-multiple-connections true
   ```

   Battle.net is a standard OpenID Connect provider, discovered from its issuer. Its `openid`
   scope asserts no email and no username, only a BattleTag, so on a first sign-in the person
   chooses their own username (the page suggests one from the tag) and the account has no
   email. `wow.profile` additionally asks the person for access to their WoW account profile
   (their characters); the site keeps each account's token from its latest sign-in. A member
   may link only one account at a provider unless it allows multiple connections, as Battle.net
   does, since many keep characters on several.

2. Sign in with the button under the logo on the front page, then make that account an admin and
   the guild leader, and turn password login off (the site has no password form, so it only
   matters for the API):

   ```sh
   bloodlegion-server users promote <the username you chose>
   bloodlegion-server users rank <the username you chose> leader
   bloodlegion-server passwords disable
   ```

   Disabling is refused while no other login source is enabled, so nobody gets locked out.

3. Optionally, let members unlink Battle.net accounts from their profile (it never lets them
   unlink their last way to sign in):

   ```sh
   bloodlegion-server oauth2-providers update battlenet --allow-disconnection true
   ```

4. Optionally, let members link their Discord account. Create an application at
   <https://discord.com/developers/applications> with the redirect URL
   `<ORIGIN>/auth/oauth2/callback`, then:

   ```sh
   bloodlegion-server oauth2-providers add \
       --slug discord --name Discord \
       --issuer https://discord.com --client-id ... --client-secret ... \
       --scope "openid identify"
   bloodlegion-server oauth2-providers update discord --connection-only true --allow-disconnection true
   ```

   Discord is an OpenID Connect provider too. Connection-only, it is never a way to sign in: the
   front page offers no Discord button, and a linked Discord account never counts as a way in, so
   every member keeps at least one Battle.net account. Members link it from their profile, one
   Discord account each, and may unlink it.

A member may link several Battle.net accounts from their profile page (`/profile`), and sign in
with any of them. Linking signs in at Battle.net again, asking it to prompt for an account; if
Battle.net signs straight back into an account already linked, the page says so, and signing out
at battle.net first lets the person pick another. A member can never unlink their last Battle.net
account. An unlinked account (Battle.net or Discord) stays theirs: it no longer signs them in, no
other account can link it, and they can link it again from their profile.

The rest:

```sh
bloodlegion-server users list
bloodlegion-server users demote <username>
bloodlegion-server users rename <username> <new username>
bloodlegion-server users rank <username> <rank>  # leader, officer, raider, trial, member, public
bloodlegion-server users characters <username>   # the Forever characters on each linked Battle.net account
bloodlegion-server users characters <username> --raw --protected  # Blizzard's JSON, with each character's protected profile
bloodlegion-server characters seed              # test characters: four per class, linked to no one
bloodlegion-server characters unseed            # remove them (keeps any that raided or won loot)
bloodlegion-server users disable <username>     # suspend: sessions stop, login refused
bloodlegion-server users enable <username>
bloodlegion-server passwords status | enable
bloodlegion-server oauth2-providers list
bloodlegion-server oauth2-providers remove <slug>
bloodlegion-server oauth2-providers update <slug> --allow-registration <bool> --allow-disconnection <bool> --allow-multiple-connections <bool> --connection-only <bool>
bloodlegion-server oauth2-providers add --help  # any OpenID Connect or plain OAuth2 provider
bloodlegion-server rotate-jwk                   # rotate the OpenID Connect signing key
```

`oauth2-providers add` takes `--claim claim=target` mappings (targets: `username`, `email`,
`first_name`, `last_name`, `is_email_verified`, and for plain OAuth2 `subject`). Omit every mapping
to use the standard OpenID Connect claims. Whenever a provider asserts no usable username, the
person picks their own on first sign-in; `:normalize` on a username mapping instead coerces the
asserted value into the username shape. Mapping an `email` is optional throughout: an account may
have none.

Usernames are 2 to 32 characters, a letter then letters and digits. The capitalization the person
chose is kept for display; sign-in and uniqueness are case-insensitive.

## The guild

The loot tracker from the old site (Project Blood Legion, a Django app for a Classic realm), reshaped
for WoW: Forever. Every page needs a signed-in member; leaders and officers (and superusers) make
the changes.

- **Ranks**: leader, officer, raider, trial, member, friend, public. Anyone can sign in, so new
  accounts are public until an officer gives them a rank (the Discord bot keeps no role for the
  public). A friend of the guild sees its pages, as everyone but the public does.
  Officers set ranks on a player's page (`/@username`, the username lowercase, which any other
  capitalization redirects to for good; linked from the roster: the player's rank and characters,
  for members); only the leader makes or unmakes officers, and only a superuser
  (or the CLI) makes or unmakes the leader or sets their own.
- **Characters** have a first and a last name (2 to 24 letters each) and no realm: Forever has
  rulesets instead, and everyone on one plays together, so a full name is unique across the site, the
  database too, whatever its capitalization. A character's page is its name, lowercase:
  `/roster/garr-bonecrush` (names are letters only, so the hyphen is never part of one; another
  capitalization redirects there for good). Each
  has a class and, once recorded, a race: Classic's eight and Forever's Skyborne, Windshaper
  Skyborne for the Horde and High Order Skyborne for the Alliance (`wow::catalog::RACES`, served at
  `/api/wow/races`; any race may be any class), and, once recorded, a sex, which picks the race's
  portrait (`static/wow/races`, from Forever's character creation; none shows without one), and a
  level (1 to 60, and when it reached 60). Only officers add, edit, and remove them, for a member or for no account (a pug who won loot,
  which only the administrator is sent, and officers where they record raids and loot:
  `GET /api/characters?unclaimed=true`). A character's notes are written by its player and read by
  officers (the planner's Notes tab, `/planner/notes`). **A main is the account's**
  (`users.main_character_id`), not a flag on a character: one of the member's own characters, or
  none. A member's first character becomes it; a character handed to another player, or deleted,
  stops being its old player's main (the database clears it: a foreign key on the pair and
  `tf_characters_owner_changed`). The API still says of each character whether it is its player's
  main (`is_main`), and setting it on a character makes it the main.
- **Battle.net characters**: every Battle.net sign-in (or link) reads the account's Forever
  characters from the profile API (`profile-forever-us`), in the background so a sign-in never
  waits on it, into the same characters. One with a site character's Battle.net id or name is
  linked to it (its level raised, and a race and sex nobody recorded filled in), which goes to the
  account's member when nobody plays it yet (becoming their main if they have none: their highest
  in the guild, else their highest); one another member plays stays theirs. Any other is added as
  the member's: on their page, and **on the roster only once a roster upload names it** (Guilded),
  like every character (`wow::battlenet`). One Battle.net stops listing is unlinked from the account
  (keeping the game's id), and removed if no roster upload ever named it and it never raided or won
  loot. Officers see them all under Battle.net characters (`/admin/battlenet`), each marked
  Guilded or not. **A sign-in is the only way the site
  learns a character's Battle.net account** (`battlenet_subject`, with `battlenet_seen_at` the time
  it was last read): a roster upload knows only the character's own id (from its GUID), and an
  officer giving a character to a member is the site's say.
  Officers can also read a member's characters without waiting for a sign-in (Users → Read
  characters, `POST /api/admin/users/{id}/battlenet-sync`), with the token from their last
  sign-in, which Battle.net keeps good for about a day. Members who signed in before the read went
  live are listed by `bloodlegion-server users battlenet-unread`, and `--sign-out` signs out their
  sessions so their next visit is a fresh Battle.net sign-in that reads them.
- **Users**: officers see every account (Administration → Users, `/admin/users`;
  `GET /api/admin/users`) with the Battle.net and Discord accounts it signed in with (a BattleTag,
  a Discord username) and every character linked to it (in their class colors, each linking to
  its page, with its level and Main and Guilded badges), filtered to those with no
  Battle.net or no Discord. They rename an account there (`PUT /api/admin/users/{id}/username`),
  under signup's rules (`users::admin`).
- **Characters**: officers see every character (Administration → Characters,
  `/admin/characters`; `GET /api/admin/characters`, `characters::admin`), guilded or not and
  played or not, with its player, its rank in game, when a Battle.net sign-in last listed it, and
  Main and Guilded badges, filtered to those guilded, not guilded, or nobody's. The roster page
  lists every character in the guild, mains and alts, with its player and its rank in game (not
  the player's site rank), filtered by Mains only (off by default: each player's main, so not a
  character nobody plays) and by its player's rank (a character nobody plays counts as a
  member's; the public start hidden and only officers see that filter); the race to 60 races
  only the guild's characters.
- **The armory**: each character's page links to its page in Blizzard's armory
  (`worldofwarcraft.blizzard.com/en-us/forever/us/armory/character/eyl-gg`, its name lowercase),
  from level 10: the armory has no character below it (the API answers "not found"), so the page
  shows no link and the check lists those apart, under "Below level 10".
  The same profile is in the API (`/profile/wow/character/eyl-gg`, `profile-forever-us`), read with
  the site's own token from the `battlenet` sign-in client (client credentials): level, class,
  race, sex, ruleset, and guild. Officers check every character on the roster against it
  (Administration → Armory check, `/admin/armory`; `POST /api/admin/armory-check`, or
  `bloodlegion-server characters armory-check [--fill]`; `characters armory <eyl-gg> [--raw]` shows
  one): it lists where the site and the armory differ and the characters the armory does not have,
  and filling in takes a race nobody recorded, the armory's sex (most recorded before sexes were
  optional were the old default, female), the armory's ruleset (a character's never changes in
  game, and the site's may be a guess), and a level the site has lower. A level the site has
  higher is left alone and not listed (the armory lags a roster upload); anything else that
  differs is only listed, for an officer to fix.
- **Rulesets**: Forever has rulesets instead of realms (Normal, PvP, Roleplay, RP-PvP, Hardcore).
  A character's ruleset is null until someone knows it. Battle.net's listing of an account's
  characters has no ruleset (nor a realm), so the characters a sign-in lists without one are
  looked up in the armory right after (`battlenet::armory_rulesets`); one the armory does not have
  yet (below level 10) stays unknown until an armory fill, or an officer picks it. The one
  exception is the guild's roster: its characters are on the guild's realm, so those a roster
  upload names take the guild's ruleset (Administration's "Ruleset", `guild_settings.ruleset`,
  unknown until an officer sets it) when nobody knows theirs, on every upload and when the
  setting is saved.
- **Raids** are one night in a zone, with the characters who came and the loot they won. The zones,
  their sizes, and their bosses are a file in the repository
  (`crates/bloodlegion-server/data/raids.json`): Barrow Deeps (10), Hyjal Summit (20), and Onyxia's
  Lair (40). It is embedded and synced to the database (`raid_zones`, which caps attendance) on
  every migrate like the item snapshot below. A raid's start is stored as local time (`starts_local`, the guild's clock: 8 PM) with
  its time zone; the database derives the instant (`starts_at`). A raid keeps the zone it was
  scheduled in.
- **Administration** (`/admin` and the pages under it) is for the leader and officers as well as
  superusers. Only superusers set the Discord bot's token and server, link or unlink someone else's
  Discord account (whoever holds a linked account can sign in as that member), point one of the
  bot's roles at another, give the Leader or Officer role in bulk, or manage accounts and sign-in
  providers. Site ranks keep their own rules (above). It holds the guild's time zone (default `America/New_York`) and
  the time raids usually start (default 20:00), which a new raid is scheduled in and defaults to.
- **The raid builder**, on each raid's page: the raid's groups of five (two for the Barrow Deeps,
  four for Hyjal Summit, eight for Onyxia's Lair), with the roster beside them. Everyone on a raid
  stands in a group; there is no bench. Officers drag people in from the roster (or click one, then
  a free slot), move them between slots (onto someone swaps the two), switch the spec someone plays
  that night, and drag them back to the roster (or ×) to take them off; everyone sees the layout.
  Alongside, what the raid brings: the roles, buffs, debuffs, utility (combat resses, dispels,
  interrupts), and last each group's group-only buffs; it is no taller than the groups, and
  scrolls. Officers can hide a group, empty or not ("Hide" on it; every group is shown at first):
  everyone else then sees neither the group nor anyone in it (nor counts them, in the raid
  listings or a character's raids), while officers see it dashed and
  marked "Hidden", with "Show" to bring it back (`raids.hidden_groups`,
  `PUT /api/raids/{id}/hidden-groups`).
- **Availability** (`/availability`, members and above): when each player (an account, whichever
  character they bring) can raid, an hour at a time from 6 PM to 2 AM on the guild's clock, free
  (green) or maybe (yellow); an hour left blank is not free. A day runs 6 AM to 6 AM, so 1 AM
  Thursday counts as Wednesday night. Each player keeps a weekly pattern ("Every week", from the
  Tuesday reset) and can mark dates, such as launch night, which then have their own hours and
  ignore the pattern that day ("Use weekly" undoes it). A click cycles an hour, and a drag
  paints the block it covers. Officers get a second tab, "The guild": each hour of a raid week
  with how many are free and how many more maybe, filtered by rank; clicking an hour lists who,
  and below are those who have not filled anything in. A character's roster page also shows
  its player's availability to officers, a raid week at a time or as their weekly pattern
  (`availability_weekly`, `availability_days`; `GET /api/availability` and
  `/api/availability/users/{id}` for officers, `/api/availability/self` for one's own).
- **The raid planner** (`/planner`): one raid week at a time, its raids grouped by zone (a
  lockout: every zone resets on the same day), each zone with one **bench** to the left of its
  raids: the guild's characters not in any of them, at 60 unless "Below level 60 too" is ticked,
  one line each with its player, sorted by player (main first) and then the characters nobody
  plays. Each character is on a zone's bench or in one of its raids: moving them in takes them
  off it, and taking them out puts them back. Someone in another zone's raid stays on the bench;
  putting them in a raid at the same time asks to move them. A
  raid's own page has the same bench, of everyone not in it. Raids have no names: a
  zone's raids in a week are numbered ("Onyxia's Lair 2"), and "Add a group" adds another of the
  same zone at the same time. A player (an account, whichever of their characters) is in one raid
  at a time: raids starting within three hours of each other overlap (`raids::RAID_LENGTH`). A
  character is saved to a zone for the raid week. The server refuses either; dropped on a raid
  from the other raid, the planner offers to move the player instead.
- **Specs and talents**: a character plays any of its class's specs, each with the notable talents
  it takes there, the ones that change what a character brings (`wow::catalog`); at most one is
  its main (or none). In a raid each plays one of them: the one picked that night, else the main,
  else the only one. What each class, spec,
  and talent brings is `raids::effects`: Classic's to start, to correct as Forever's become known.
  Characters not linked to a member show no player.
- **Weeks** number the lockouts (`raids::calendar`). The raids open December 9, 2026 at 6 PM New
  York time, kept as that wall-clock time and zone (the timezone database is bundled into the
  binary). Lockouts reset every Tuesday at 15:00 UTC, so in local time the reset moves by an hour
  with daylight saving. Week 1 runs from the release to the first reset (December 15); each reset
  starts the next. A raid's week is derived from its start, never stored, so moving the release
  renumbers everything.
- **Zones and bosses** come only from `data/raids.json` (bosses in encounter order): one added to
  the file is added, and one removed from it is removed, unless something refers to it (a zone's
  raids or priorities, a boss's loot or priorities); then it stays, last. Officers do not edit
  them; to add a raid or a boss, add it to the file and deploy.
- **Items** are entered as the guild meets them, since Forever's raids are new: recording loot by
  item name creates the item on first sight. A boss's page shows how often each item dropped.
- **The item database** is a local mirror of the game's (`game_items`), with tooltips and icons
  served from it: no third-party tooltip script. It is a snapshot in the repository
  (`crates/bloodlegion-server/data/game-items`: `items.json`, one item a line, and the icons) that
  the server embeds. Every migrate, so every start, loads it when its hash differs from the one last
  loaded: the site works offline, and each deploy has the items of its own commit. A snapshot that
  no longer has an item drops it, unless the guild has won it. The Items page browses it, 50 at a
  time; recording loot searches it, and a guild item picked from it is linked by the game's item id.

  The snapshot has **no items for now**: Battle.net does not serve Forever's yet, and Classic
  Era's are not Forever's, so loading them would show the wrong loot. It keeps the game's icons, which Forever's
  items will mostly share; a load keeps every icon in the snapshot, used or not. The code stays,
  ready for the real items; see [Blizzard's data](#blizzards-data).

- **Questions**: officers ask yes-or-no questions; members answer and may change their minds.

### The race to 60

For the launch only: the front page lists the two highest characters of each class, and anyone
tied with the second, highest first; of those at 60, whoever got there first. Officers set levels
and the time a character reached 60 (from the player's screenshot) on its page, or the addon and
the client keep them current:

1. **The addon** reads the guild roster on login, on `/reload`, and whenever the game refreshes the
   guild list, and saves each member's level, class, GUID, guild rank (its name and number, 0 the
   guild master), and the first time it saw them at 60 in
   `WTF/Account/<ACCOUNT>/SavedVariables/BloodLegion.lua`. It keeps one roster for each guild the
   account's characters are in (`BloodLegionDB.rosters`, by name: WoW gives addons no guild id),
   and turns on the guild list's offline members so it sees everyone. A scan that names every member drops anyone saved before who is no longer in the
   list (they left); one that missed some only adds. The game writes the file on `/reload` and
   logout.
2. **The client** (`bloodlegion-client`) sends it to the site (`POST /api/characters/roster`)
   whenever the game rewrites it, every guild's roster in it (the site turns down the ones not its
   guild, which the client skips; it also reads an older addon's single `BloodLegionDB.roster`),
   for every account in the game folder (by default
   `C:\Program Files (x86)\World of Warcraft\_forever_`; `--game` for another, `--file` for one
   file). It signs in as an officer through the site's own OAuth2 (a public client with PKCE, back
   to any free loopback port: a registered `http://127.0.0.1/callback` takes any port), asking for
   the `roster` scope, and keeps the refresh token in the user's config folder. It is registered
   once on the server, and its id (no secret, for a public client) is the client's default
   `--client-id`; a local site needs its own:

   ```sh
   bloodlegion-server oauth2-clients add --name "Blood Legion Client" --public \
       --redirect-uri http://127.0.0.1/callback --auto-consent "openid roster"
   ```

   Then, on the computer that plays:

   ```sh
   cargo run -p bloodlegion-client -- login
   cargo run -p bloodlegion-client -- watch
   ```

3. **The site** matches each roster member to a character by its Battle.net id when the site has
   that character linked (a GUID, `Player-6934-005096AC`, ends in the id in hex), else by name (the
   roster shows `First Last`; any `-Realm` dropped, or the two names run together:
   `characters::roster`). It only ever raises a level, keeps the earliest time anyone saw a
   character reach 60, and puts a matched character's class right when the site's differs from
   the game's. It takes only the roster of the guild
   named in Administration's settings ("Name in game", `guild_settings.guild_name`, `BL` by
   default), so the site works for another guild by its name. A member
   no character matches is **added**: a new one is made with its name, class,
   level, and Battle.net id, the guild's ruleset, nobody playing it until someone claims it or a
   Battle.net sign-in links it (no race or sex until someone records them: the roster has neither). The
   client lists what it added, and any member it could not (a name or class the site does not
   take); those are also on the roster page for officers ("Not added from the roster", from
   `GET /api/admin/rosters/not-added`), each with an Add that fills in the character form, until a
   character of that name is on the site. **Only roster uploads say who is in the guild**: the
   latest upload gives every character it named, matched or added, the guild and rank in game it
   saw them with (`characters.guild`, and `guild_rank`: the game's number for the rank, 0 the
   guild master, as the armory has it; shown on the roster's "Rank" column by the rank's name),
   and clears them on every other (`roster_members`, `db::sync_in_guild`). A
   character is in the guild when its guild is the one in the settings (`in_guild(guild)` in SQL;
   there is no column of its own). Only uploads of that guild count, so renaming it there takes
   everyone out of the guild until an upload of the new name. A character's guild always comes
   with its rank: both are set or both null (`characters_guild_rank_check`; the armory names a
   character's guild, or leaves it out for one in none, but not its rank, which only Blizzard's
   guild roster has, by number, so only uploads set them). The site turns down a roster without every member's rank (Roster Without
   Ranks: the addon from 0.5.0 and its client send them), and only uploads that sent ranks
   (`roster_uploads.records_ranks`) say who is in the guild. **The roster is the guild's
   characters**: one in the guild shows there for everyone, and races to 60 as a member's, even
   while nobody plays it on the site. Any other (a member's alt out of the guild,
   a pug an officer recorded) is on its player's page, and officers find them all under
   Administration → Characters. Neither an officer
   adding a character nor a Battle.net sign-in changes it. **Ranks in game are matched to the
   site's** (`guild_ranks`, `characters::ranks`), one row per guild and rank number, with the
   guild's name for it (only the game shows the names, so the addon sends them) and the site rank
   it stands for: the rank a member of it holds on the site, which decides what they can do there.
   The site shows the numbers as the armory does, from 1 ("Rank 1" is the guild master, game rank
   0), and a rank with no name yet by that number; it stores and sends the game's own. Officers
   see the guild's ranks on Administration, under the guild ("Ranks in game": each rank's number
   and name, read-only, and what site rank it counts as, which several ranks can share). Each rank is matched the first time an upload sees it (rank 0 the leader; a rank
   named exactly as a site rank, "Officer" or "Raider" in any case, that rank; anything else, "Raider
   Alt" or "Core" among them, not compared), and officers change it there. Renaming a rank in game keeps its site rank. Administration then lists, under "Rank not as in game"
   (`GET /api/admin/rosters/rank-mismatches`), every member whose site rank is not the highest
   their characters in the guild stand for, and every member with a rank but no character in the
   guild. The site rank stays the account's and an officer changes it; nothing changes it on its
   own.

4. **Each upload is recorded**: who sent it, when, every character it named, and every character
   it changed, with the level and time at 60 before and after. Officers see them under
   Administration → Roster uploads (`/admin/rosters`), headed by how many characters are in the
   guild and the upload that says so (`GET /api/admin/rosters/standing`), and can undo one with bad
   data. Undoing puts back the characters still as that upload left them (any changed since, by a
   later upload or an officer, keep their level), removes the characters it made that are still
   nobody's and never raided or won loot, and goes back to the guild the upload before saw.

## The Discord server

The guild's Discord server is kept by a bot, the same Discord application members link (step 4
above). It keeps a role for each access level (Leader, Officer, Raider, Trial, Member, Friend; none for
the public) and six categories that follow the levels, each open to its level and those above it,
top to bottom: Officers (leader and officers), Trials (leader, officers, raiders: for feedback on
the trials, who don't see it), Raiders (leader, officers, raiders, trials), Members
(every role but Friend), Friends (every role: everyone but the public), and Public (everyone). It keeps three announcements channels
besides, at the top of the channel list in no category, where only the leader and officers post,
top to bottom: #raider-announcements, for the leader, officers, raiders, and trials;
#member-announcements, for every role but Friend; and #public-announcements, which everyone reads and whose
posts show on the front page under the poster's site account (kept in step as they are edited or
deleted; a post by someone whose Discord account is not linked to the site is not shown). A
superuser can **Hide** a post from the site (Discord keeps it, and edits or the bot reading the
channel again leave it hidden); they still see it, marked "Hidden from the site", with a **Show**
button to put it back. Under them, still at the top, it keeps #raid-helper for the Raid-Helper
bot's raid sign-ups: the leader, officers, raiders, and trials read it (and sign up with its
buttons), nobody posts in it, and one permission entry lets the Raid-Helper bot itself post, found
among the server's bots by its username, `Raid-Helper` (until it is in the server the entry is
left out, and the Discord page says so; **Set permissions** adds it once it is). It also
checks #wowhead-news, made by hand and found by its name, wherever it is: everyone reads it and
nobody posts in it. Wowhead's news still arrives, because following their channel posts through a
webhook, which no permission entry stops. The leader and officers can still post anywhere, as
Administrators.

It changes nothing in Discord on its own; on its own it only reads the server and mirrors
#public-announcements. Every change is a button an officer presses on the Discord page, and none
removes a role, category, or channel: a missing role, category, or announcements channel is made
only with **Create missing**, and its permission entries are set only with **Set permissions**. A
role or channel of the same name made by hand is taken over rather than doubled, and on its own
categories and channels it sets only its own permission entries, so others added by hand stay.
Renaming its roles or categories is fine: it keeps track by id. Linked members whose roles are off
have two buttons: **Give missing roles** gives each the role their rank calls for, and **Remove
other roles**, the only button that takes a role from anyone, takes the bot's other roles from them
(a demoted officer's Officer). Both touch only linked members and only the bot's own roles.

Someone in the server who has not linked Discord on the site (or has no site account yet) can be
given a **placeholder rank** on the Discord page: raider, trial, member, or friend, kept by their
Discord user id (leaders and officers need an account). The bot takes it for their rank, so the two
buttons above treat them as they do linked members. When the Discord account is linked to a site
account, by its member or by a superuser, the account takes the placeholder's rank if it is higher
than its own (a new account is public, so it is; linking never lowers a rank) and the placeholder
goes. People holding one of the bot's roles with neither a linked account nor a placeholder are
listed as unaccounted for, and the **Purge** button takes the bot's roles from all of them at once,
all but Leader and Officer, which run the server and are taken by hand. It removes nobody from the
server and touches none of the server's other roles.

The **Discord page** (`/admin/discord`, officers) reads the server and shows how it stands, a
heading per check: the bot's state (running, since when, last seen, its last check and error); the
server's people and bots, how many members linked Discord and are in it, and the posts kept from
#public-announcements; its **roles** and **categories** with their Discord ids (each role with its
holders against the linked members whose rank calls for it, each category with its channels), and
whether they stand top to bottom as the site has them; the announcements channels and #raid-helper, and whether they
are at the top under their own names and in order; the bot's permission entries on its categories and announcements channels, and whose are missing or
set otherwise (checked once the server has all six roles); channels in the bot's categories not
synced with them (with
permissions of their own); linked members not in the server, without their rank's role, or holding
another of the bot's roles besides; people holding one of the bot's roles who have not linked
Discord; and, last, everyone in the server with their roles, grouped: linked to the site, not
linked with one of the bot's roles, not linked with other roles only, no roles, and bots. The bot never reorders, moves, or syncs anything on its own: an order that is off has a
**Fix order** button, which moves only the bot's own roles or categories among the places they
already hold, so everything else keeps its place (except that Officer always stands right under
Leader: a role between them moves down past Officer); announcements channels out of place have a **Fix**
button that moves them to the top under their own names and puts them in order among the places
they hold there; and each unsynced channel has a **Sync**
button that gives it its category's permissions again. The server's other roles (not the bot's,
and not ones an integration keeps, such as the booster role) are listed with their holders, each
with a **Give** button that gives one of the bot's roles to everyone holding it: to move people off
a role the server is dropping, give them the bot's role, then remove the old role by hand. Each of
the bot's roles also has a **Change** button that points it at another of the server's roles by
its id (right-click the role in Server Settings, Roles, **Copy Role ID**), which needs no renaming:
the role keeps its name and holders (a tag says when the name is not the bot's, with a **Rename**
button that gives it the bot's name), and the one it replaces stays as it is. The leader's and
officers' roles should have Discord's **Administrator** permission; **Give Administrator** adds it,
keeping what else they allow, which needs the bot to have Administrator itself. Each role has its
level's color, shown beside it: Leader legendary orange (`#FF8000`), Officer epic purple
(`#A335EE`), Raider blood red (`#C41F3B`), Trial a faded blood red (`#DB7A88`), Member rare blue
(`#0070DD`), and Friend uncommon green (`#1EFF00`); the public, with no role, show in Discord's
default; **Fix colors** sets any that differ, and **Create missing** makes roles with them. The page also checks the bot's own highest
role: it should be the server's top role, since Discord lets the bot move only roles below it and
lets no one raise their own (if not, someone above it drags it to the top in Server Settings, Roles),
shown separately in the member list, and not mentionable by anyone; for the same reason these are
set by hand (the role's "Display role members separately from online members" on, "Allow anyone to
mention this role" off).

To set it up, in the application's **Bot** page turn on the **Message Content** intent (for the
announcements) and **Server Members** (for the role check), and invite it to the server (**OAuth2 →
URL Generator**, scope `bot`) with the **Administrator** permission. That is all it relies on: it
keeps no permission entry for itself, so Administrator is how it sees and manages the closed
categories and channels, and it is what lets it give Administrator to the leader's and officers'
roles (an entry it once kept for itself is removed by **Set permissions**). Then, as a superuser, enter the bot's token and the Discord server's id
(right-click the server with Developer Mode on, **Copy Server ID**) under **Discord bot** on the
Administration page (`/admin`). The token is checked with Discord, stored encrypted with
`ENCRYPTION_KEY`, and never shown again.

Until both are set there is no bot, and changing either restarts it. With several instances
running, one runs the bot at a time (a Postgres advisory lock), and another takes over within a
minute if it goes away.

## Blizzard's data

Everything the site shows of the game is vendored, so nothing reads Blizzard at run time and the
site works offline: the item snapshot above (`crates/bloodlegion-server/data/game-items`) and
the class and talent tree icons (`apps/web/static/wow/classes` and `specs`). The spell icons
(`apps/web/static/wow/spells`) are kept for later use; nothing shows or syncs them now. One command refreshes
it all, then the diff is reviewed and committed:

```sh
BATTLENET_CLIENT_ID=... BATTLENET_CLIENT_SECRET=... cargo xtask blizzard sync
cargo xtask blizzard sync --only classes   # just some: items, classes (classes needs no credentials)
```

The credentials are the `battlenet` sign-in client's. Battle.net's Game Data API is read in WoW:
Forever's namespace (`static-forever-us`), which it does not serve yet: until it does, the sync
says so and leaves the items as they are. Icons come from Blizzard's render service. A call that fails for a moment (a timeout, a 5xx, a 429) is retried.

- **Items**: exactly the items the bosses' loot tables list, with their tooltips and icon names.
  A boss in `crates/bloodlegion-server/data/raids.json` is a name, or a name and the game ids of
  what it drops, written in by hand as the guild sees them:

  ```json
  { "name": "Council of Thorns", "loot": [12345, 12346] }
  ```

  `cargo xtask blizzard search "Footwraps of Serenity"` finds an item's id by name (same
  credentials). Only icons not already vendored are downloaded, and icons no item uses any more
  are removed. An item that still fails keeps its last snapshot entry.

- **Classes**: each class's and talent tree's icon, by the game's icon name.

## Images

```sh
podman build -t bloodlegion-server -f crates/bloodlegion-server/Containerfile .
podman build -t bloodlegion-web apps/web
cargo xtask build-images   # both, tagged with the version
```

The backend container needs `ORIGIN`, `DATABASE_URL`, and `ENCRYPTION_KEY`, and listens on 8080.
The web container needs `ORIGIN` and `BACKEND_URL` (e.g. `http://bloodlegion-server:8080`), and listens on 3000. Put a reverse proxy in front that sends `/api`, `/auth`, and `/.well-known` to the backend and
everything else to the web container, and that sets `X-Forwarded-For` (the backend's login
throttle keys on it).

Every push to `main` builds the images and publishes them to the GitHub Container Registry as
`ghcr.io/<owner>/bloodlegion-web` and `ghcr.io/<owner>/bloodlegion-server`, tagged `latest` and with the
commit SHA; tags matching `v*` are published under their version (see `.github/workflows/`).

## License

Licensed under the [MIT License] or the [Apache License, Version 2.0], at your option.

## Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the
work by you, as defined in the [Apache License, Version 2.0], shall be dual licensed as above,
without any additional terms or conditions.

[Apache License, Version 2.0]: LICENSES/Apache-2.0.txt
[MIT License]: LICENSES/MIT.txt
