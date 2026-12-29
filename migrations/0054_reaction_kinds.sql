-- Which of the six reactions each one is (T7 of
-- `odd/tasks/muro-interaccion.md`; S5 and S10).
--
--   * `post_reactions.kind`: a stable key, never the emoji, which only the
--     screen knows: like 👍, love ❤️, clap 👏, party 🎉, laugh 😂, wow 😮.
--
-- Until now there was only one, «me gusta»: the existing ones become it.
-- From here on it is always said, so there is no default. The primary key
-- (post_id, employee_id) stays: one per person and publication, whichever.

ALTER TABLE post_reactions
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'like'
        CONSTRAINT post_reactions_kind_check
        CHECK (kind IN ('like', 'love', 'clap', 'party', 'laugh', 'wow'));

ALTER TABLE post_reactions ALTER COLUMN kind DROP DEFAULT;
