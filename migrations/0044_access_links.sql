-- Access links (T10a of `odd/tasks/usuarios-roles-ajustes.md`, S3 and S10,
-- the parent's defaults of L8): Nexo sends no e-mail, so RR.HH. copies a
-- link and shares it, and the person chooses their password on a public
-- page. Two purposes:
--   * 'invitation': the account of a person who has not signed in yet
--     ("Sin ingresar"); valid for 7 days;
--   * 'reset': a new password for an existing account; valid for 24 hours.
--     The current password keeps working until the link is used.
--
-- Only the SHA-256 of the token is stored (like `sessions.token_hash`,
-- 0011); the token itself lives only in the link RR.HH. copies. One live
-- link per account and purpose (the primary key): issuing a new one
-- replaces the previous one, so the old token stops working. A link is
-- deleted when it is used (single use; using one deletes every link of the
-- account), when the account's legajo is deactivated, and with the account.
-- `expires_at` is written by the application from the instant it issues the
-- link, and compared with the instant of the request: never with the
-- database clock.
CREATE TABLE access_links (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose TEXT NOT NULL CHECK (purpose IN ('invitation', 'reset')),
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    token_hash BYTEA NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    expires_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, purpose)
);
