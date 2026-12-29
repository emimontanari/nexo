-- Scheduling a publication of the Muro (T12 of
-- `odd/tasks/muro-interaccion.md`, issue #78; S7 and S12).
--
--   * `posts.publish_at`: the instant it is for; NULL, published as it was
--     created. It is what its card is dated with, and it is only compared
--     with the instant of a request, to know whether its time came.
--
--   * `posts.seq` is NULL until it comes out: a scheduled one has no place in
--     the feed, and that is what says that only its author has it. Nothing
--     runs in the background: the first request that reads the feed, or
--     publishes in it, once its time came gives it the next value of
--     `posts_seq`, above whatever was published before.
--
--   * `posts_schedule_check`: only what somebody writes on the wall is
--     scheduled; never the news nor what announces a recognition.
--   * `posts_pending_check`: only a scheduled one lacks its place, and one
--     without it is not pinned.
--
-- No publication was scheduled until now: every one keeps its place and
-- stays as it was.

ALTER TABLE posts ADD COLUMN publish_at TIMESTAMPTZ NULL;

ALTER TABLE posts
    ALTER COLUMN seq DROP NOT NULL,
    ADD CONSTRAINT posts_schedule_check
        CHECK (publish_at IS NULL OR (kind = 'post' AND NOT automatic)),
    ADD CONSTRAINT posts_pending_check
        CHECK (seq IS NOT NULL OR (publish_at IS NOT NULL AND NOT pinned));

-- The ones that have not come out, by when they do.
CREATE INDEX posts_pending_idx ON posts (tenant_id, publish_at, id) WHERE seq IS NULL;
