-- Polls in the publications of the Muro (T10 of
-- `odd/tasks/muro-interaccion.md`; S6 and S12).
--
--   * `posts.has_poll`: whether it has one. Only then may its text be blank,
--     since the question is enough, and only one of the wall may: the news
--     have no polls (`posts_poll_check`).
--
--   * `polls`: the question of a publication, one at most. `closes_at` is the
--     instant from which nobody votes; NULL, never. It is only compared with
--     the instant of a request, and orders nothing. The key to `posts`
--     carries `has_poll`, always true here, which nobody writes: no
--     publication has a poll without saying so.
--
--   * `poll_options`: what is voted, by `position`, from 1 to 6. That there
--     are at least two is the server's to see to.
--
--   * `poll_votes`: one row per person and poll, which another vote changes,
--     for an option of that same poll. Nothing else is kept of a vote, nor
--     when it was.
--
-- Every key carries the company, so nobody votes in another one's. Nothing is
-- deleted by them: whoever deletes a publication deletes its votes, options
-- and poll first, in that order.
--
-- No publication has a poll until now, and every one stays as it was.

ALTER TABLE posts ADD COLUMN has_poll BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE posts
    DROP CONSTRAINT posts_body_check,
    ADD CONSTRAINT posts_body_check
        CHECK (length(body) <= 2000 AND (has_poll OR length(trim(body)) > 0)),
    ADD CONSTRAINT posts_poll_check CHECK (kind = 'post' OR NOT has_poll),
    ADD CONSTRAINT posts_poll_key UNIQUE (tenant_id, id, has_poll);

CREATE TABLE polls (
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    post_id UUID PRIMARY KEY,
    has_poll BOOLEAN NOT NULL GENERATED ALWAYS AS (TRUE) STORED,
    question TEXT NOT NULL,
    closes_at TIMESTAMPTZ NULL,
    CONSTRAINT polls_question_check
        CHECK (length(trim(question)) > 0 AND length(question) <= 200),
    CONSTRAINT polls_tenant_post_key UNIQUE (tenant_id, post_id),
    CONSTRAINT polls_post_fk
        FOREIGN KEY (tenant_id, post_id, has_poll) REFERENCES posts (tenant_id, id, has_poll)
);

CREATE TABLE poll_options (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    post_id UUID NOT NULL,
    position SMALLINT NOT NULL,
    body TEXT NOT NULL,
    CONSTRAINT poll_options_position_check CHECK (position BETWEEN 1 AND 6),
    CONSTRAINT poll_options_body_check
        CHECK (length(trim(body)) > 0 AND length(body) <= 100),
    CONSTRAINT poll_options_position_key UNIQUE (post_id, position),
    CONSTRAINT poll_options_poll_key UNIQUE (tenant_id, post_id, id),
    CONSTRAINT poll_options_poll_fk
        FOREIGN KEY (tenant_id, post_id) REFERENCES polls (tenant_id, post_id)
);

CREATE TABLE poll_votes (
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    post_id UUID NOT NULL,
    employee_id UUID NOT NULL,
    option_id UUID NOT NULL,
    PRIMARY KEY (post_id, employee_id),
    CONSTRAINT poll_votes_option_fk
        FOREIGN KEY (tenant_id, post_id, option_id)
        REFERENCES poll_options (tenant_id, post_id, id),
    CONSTRAINT poll_votes_employee_fk
        FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id)
);
