/*
# The guild's ruleset

Characters a roster upload names are on the guild's realm, so they take the guild's ruleset when
nobody knows theirs; it is null until a superuser sets it. Setting it fills in those characters'
unknown rulesets, as every upload does after. Every other character's ruleset still comes only
from the armory or an officer.
*/

ALTER TABLE guild_settings
    ADD COLUMN ruleset text
        CONSTRAINT guild_settings_ruleset_check
        CHECK (ruleset IN ('normal', 'pvp', 'roleplay', 'roleplay-pvp', 'hardcore'));
