-- The order of the publications of the Muro and of Noticias (T6 of
-- `odd/tasks/muro-interaccion.md`; S11): what the feed is read by, and
-- where each of its pages starts.
--
--   * `posts.seq`: its place among all of them, the next value of
--     `posts_seq` as it is published. The highest, the last one published,
--     goes first. It is not a time: a clock that steps back moves nothing
--     (0043), and no two are the same, so a page goes on exactly where the
--     one before ended. The place among the pinned ones is still `pin_seq`.
--
-- Until now the feed was read by `created_at`, newest first, and nothing
-- said which of two of the same instant went first. The existing ones keep
-- that order: numbered by `created_at` and, of one instant, by `id`, so the
-- newest (the highest `id`) goes first. This is the only place where a date
-- decides it. Every other column stays as it was.

ALTER TABLE posts ADD COLUMN seq BIGINT;

CREATE SEQUENCE posts_seq OWNED BY posts.seq;

UPDATE posts p
   SET seq = o.n
  FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS n
          FROM posts) o
 WHERE p.id = o.id;

SELECT setval('posts_seq', COALESCE(max(seq), 0) + 1, false) FROM posts;

ALTER TABLE posts
    ALTER COLUMN seq SET DEFAULT nextval('posts_seq'),
    ALTER COLUMN seq SET NOT NULL,
    ADD CONSTRAINT posts_seq_key UNIQUE (seq);

CREATE INDEX posts_tenant_kind_seq_idx ON posts (tenant_id, kind, seq DESC);
