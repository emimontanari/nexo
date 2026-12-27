-- Moderating the Muro and Noticias (T2 of `odd/tasks/muro-interaccion.md`,
-- issue #72; S8 and S12): which publications were not written by their
-- author but by Nexo.
--
-- Giving a recognition publishes it on the wall in the name of who gives it
-- (`src/culture.rs`). Its author deletes what they wrote; one of these is
-- deleted only by who moderates (S12), so it has to say what it is.
--
--   * `posts.automatic`: whether Nexo wrote it to announce a recognition.
--     Every other publication, the default, was written by its author.
--
-- The existing ones become automatic: a wall post of who gave a recognition
-- of the same company, with the text the application writes. The names in
-- it are those of the day it was published, so what is compared is its
-- form and the words of the recognition at its end. Every other column
-- stays as it was.
--
-- The new permission, `comunicacion.moderar`, needs nothing here: nobody but
-- Administrador holds it by default, and Administrador's are never stored
-- (0042).

ALTER TABLE posts ADD COLUMN automatic BOOLEAN NOT NULL DEFAULT FALSE;

UPDATE posts p SET automatic = TRUE
FROM recognitions r
WHERE r.tenant_id = p.tenant_id
  AND r.from_employee_id = p.author_id
  AND p.kind = 'post'
  AND p.body LIKE '🏆 % reconoció a % por %'
  AND right(p.body, char_length(r.message) + 2) = ': ' || r.message;
