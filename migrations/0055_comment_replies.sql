-- The replies to the comments of the Muro and of Noticias, and the order of
-- both (T8 of `odd/tasks/muro-interaccion.md`; S3 and S11).
--
--   * `post_comments.seq`: its place among all of them, the next value of
--     `post_comments_seq` as it is written, as 0053 did for the
--     publications. The lowest, the first one written, goes first; what
--     comes after one is what has a higher place, never a later time.
--
--   * `post_comments.parent_id`: the comment it is a reply to; NULL, it is a
--     comment of the publication.
--
--   * `post_comments_parent_fkey`: that comment is of the same company and
--     publication, and is not a reply itself, so there is one level. The key
--     carries two generated columns that nobody writes: `is_reply`, which
--     level it is, and `parent_is_reply`, always false, which level its
--     parent has to be. It is a key and not a trigger because it also holds
--     from the other side, with two transactions at once: one with replies
--     does not become a reply, nor changes publication. Nothing is deleted
--     by it: whoever deletes a comment deletes its replies first, or in the
--     same statement.
--
-- Until now the comments were read by `created_at` and, of one instant, by
-- `id`. The existing ones are numbered in that order and keep it; this is the
-- only place where a date decides it. None of them is a reply. Every other
-- column stays as it was.

ALTER TABLE post_comments ADD COLUMN seq BIGINT;

CREATE SEQUENCE post_comments_seq OWNED BY post_comments.seq;

UPDATE post_comments c
   SET seq = o.n
  FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS n
          FROM post_comments) o
 WHERE c.id = o.id;

SELECT setval('post_comments_seq', COALESCE(max(seq), 0) + 1, false) FROM post_comments;

ALTER TABLE post_comments
    ALTER COLUMN seq SET DEFAULT nextval('post_comments_seq'),
    ALTER COLUMN seq SET NOT NULL,
    ADD CONSTRAINT post_comments_seq_key UNIQUE (seq);

ALTER TABLE post_comments
    ADD COLUMN parent_id UUID NULL,
    ADD COLUMN is_reply BOOLEAN NOT NULL GENERATED ALWAYS AS (parent_id IS NOT NULL) STORED,
    ADD COLUMN parent_is_reply BOOLEAN NOT NULL GENERATED ALWAYS AS (FALSE) STORED;

ALTER TABLE post_comments
    ADD CONSTRAINT post_comments_level_key UNIQUE (tenant_id, post_id, id, is_reply),
    ADD CONSTRAINT post_comments_parent_fkey
        FOREIGN KEY (tenant_id, post_id, parent_id, parent_is_reply)
        REFERENCES post_comments (tenant_id, post_id, id, is_reply);

CREATE INDEX post_comments_parent_idx ON post_comments (parent_id) WHERE parent_id IS NOT NULL;
