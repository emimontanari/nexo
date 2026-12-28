-- Who viewed each publication of the Muro and of Noticias (T9 of
-- `odd/tasks/muro-interaccion.md`; S4, S9 and S12).
--
--   * `post_views`: one row per publication and person, however many times
--     they view it; never its author, which the server sees to.
--
--   * `post_views.seq`: its place among all of them, the next value of
--     `post_views_seq` as it is written, as 0055 did for the comments. The
--     list of who viewed a publication goes by it, the first one first, and
--     its next page is what has a higher place. When each one viewed it is
--     not kept: nothing says it.
--
--   * Both keys carry the company, so nobody views a publication of another
--     one; `posts` gets the UNIQUE (tenant_id, id) it needs, as `employees`
--     did in 0025. Nothing is deleted by them: whoever deletes a publication
--     deletes its views first.
--
-- Until now nothing recorded it, so every publication starts without any.

ALTER TABLE posts
    ADD CONSTRAINT posts_tenant_id_id_key UNIQUE (tenant_id, id);

CREATE SEQUENCE post_views_seq;

CREATE TABLE post_views (
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    post_id UUID NOT NULL,
    employee_id UUID NOT NULL,
    seq BIGINT NOT NULL DEFAULT nextval('post_views_seq'),
    PRIMARY KEY (post_id, employee_id),
    CONSTRAINT post_views_seq_key UNIQUE (post_id, seq),
    CONSTRAINT post_views_post_fk
        FOREIGN KEY (tenant_id, post_id) REFERENCES posts (tenant_id, id),
    CONSTRAINT post_views_employee_fk
        FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id)
);

ALTER SEQUENCE post_views_seq OWNED BY post_views.seq;
