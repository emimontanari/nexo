-- S1 of odd/tasks/zona-horaria-empresa.md: every company has a time zone
-- (an IANA name), and "today" and the dates shown from stored instants are
-- days in it. Existing companies and new ones get Buenos Aires. Additive:
-- no stored instant changes.
--
-- No CHECK against the zones Postgres knows: a CHECK cannot read
-- pg_timezone_names, and a function that does would make a dump fail to
-- restore on a server whose zone database dropped a name. The single
-- accessor (src/leaves/clock.rs) validates the value on every read and
-- falls back to the default with a logged warning.
ALTER TABLE organizations
    ADD COLUMN time_zone TEXT NOT NULL DEFAULT 'America/Argentina/Buenos_Aires';
