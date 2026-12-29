-- Pinning a publication of the Muro or of Noticias from its menu (T5 of
-- `odd/tasks/muro-interaccion.md`, issue #73; S2, S8 and S12): the order the
-- pinned ones were pinned in.
--
--   * `posts.pin_seq`: its place among the pinned ones, the next value of
--     `posts_pin_seq` when it is pinned; NULL while it is not. The highest,
--     the last one pinned, goes first. It is not a time: a clock that steps
--     back moves nothing (0043). Pinned again, it takes the next value.
--   * `posts_pin_check`: `pinned` and `pin_seq` say the same, always.
--
-- Until now only a news item could be pinned, as it was published, and
-- nothing says when: the pinned ones were read newest first. The existing
-- ones keep that order: numbered by `created_at` and, of one instant, by
-- `id`, so the newest (the highest `id`) goes first. This is the only place
-- where a date decides it. Whatever is pinned from now on goes above them.
-- Every other column stays as it was.

ALTER TABLE posts ADD COLUMN pin_seq BIGINT NULL;

CREATE SEQUENCE posts_pin_seq OWNED BY posts.pin_seq;

UPDATE posts p
   SET pin_seq = o.n
  FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS n
          FROM posts
         WHERE pinned) o
 WHERE p.id = o.id;

SELECT setval('posts_pin_seq', COALESCE(max(pin_seq), 0) + 1, false) FROM posts;

ALTER TABLE posts
    ADD CONSTRAINT posts_pin_check CHECK (pinned = (pin_seq IS NOT NULL));
