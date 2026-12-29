-- Editing a publication of the Muro or of Noticias (T3 of
-- `odd/tasks/muro-interaccion.md`, issue #72; S1 and S12): which ones their
-- author changed after publishing them.
--
--   * `posts.edited_at`: when it was last edited; NULL, never. Its card says
--     «editada» when there is one. Nothing is ordered nor compared by it: the
--     feed keeps the order of `created_at`.
--
-- Nothing could be edited until now, so every existing one starts without it.

ALTER TABLE posts ADD COLUMN edited_at TIMESTAMPTZ NULL;
