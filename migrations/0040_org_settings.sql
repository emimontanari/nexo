-- General settings of the organization (S4, S6 and S11 of
-- `odd/tasks/usuarios-roles-ajustes.md`, T4 and T6): the support e-mail the
-- people of the company see, its language and its brand colour (colour
-- only, no logo: S11). The name (0010) and the time zone (0015) already
-- live in `organizations`.
--
-- Additive and safe on a populated database and on an empty one: no row
-- changes, and every existing organization keeps exactly what it shows
-- today:
--   * `support_email` stays empty until an admin saves the settings (the
--     form asks for it; nothing is made up here);
--   * `locale` is 'es-AR', the only language Nexo speaks for now;
--   * `brand_color` stays empty: the default Nexo blue of the tokens
--     (`style/tailwind.css`), so the app renders as before.
--
-- The application validates and normalizes every value before writing
-- (`src/settings.rs`); the CHECKs keep the stored shape: an e-mail within
-- the length an address may have, a known language, and an upper-case
-- `#RRGGBB` colour.

ALTER TABLE organizations
    ADD COLUMN support_email TEXT NULL
        CHECK (support_email IS NULL OR char_length(support_email) BETWEEN 3 AND 254),
    ADD COLUMN locale TEXT NOT NULL DEFAULT 'es-AR'
        CHECK (locale IN ('es-AR')),
    ADD COLUMN brand_color TEXT NULL
        CHECK (brand_color IS NULL OR brand_color ~ '^#[0-9A-F]{6}$');
