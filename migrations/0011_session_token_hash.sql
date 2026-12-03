-- Session hardening (issue #2): the sessions table stores only the SHA-256
-- of each session token (`token_hash`, 32 bytes); the plaintext token lives
-- solely in the browser's httpOnly cookie.
--
-- Existing rows hold plaintext tokens; they are invalidated (users sign in
-- again) instead of converted, so no plaintext token survives this migration.
DROP TABLE sessions;

CREATE TABLE sessions (
    token_hash BYTEA PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL
);

-- Purging expired sessions (at startup and on every login) scans by expiry.
CREATE INDEX sessions_expires_at_idx ON sessions(expires_at);
CREATE INDEX sessions_user_id_idx ON sessions(user_id);
