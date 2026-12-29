-- Editing a comment of the Muro or of Noticias (T4 of
-- `odd/tasks/muro-interaccion.md`; S11 and S12): which ones their author
-- changed after writing them.
--
--   * `post_comments.edited_at`: when it was last edited; NULL, never. It says
--     «editado» when there is one. Nothing is ordered nor compared by it: the
--     comments keep the order of `created_at`.
--
-- Nothing could be edited until now, so every existing one starts without it.

ALTER TABLE post_comments ADD COLUMN edited_at TIMESTAMPTZ NULL;
